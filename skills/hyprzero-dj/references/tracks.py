"""Load a project audio resource onto a HyprZero DJ Deck. Paste this file at the
top of a Python project_script BODY, then call:

    return load_track(project, media, deck, "resource-id")

deck is the Deck's integer module ID. The call waits for BeatThis analysis
(progress and Cancel are shown by the host), then applies one Undo step: the
track with its name and duration and, for one uniform tempo segment, the
adopted beat grid. Budget: about 6 calls plus one per 32 project resources.
"""


def resource_name(project, base, resource):
    offset = 0
    while offset is not None:
        page = project.resources({"base": base, "offset": offset, "limit": 32})
        for item in page["items"]:
            if item["id"] == resource:
                return item["material"]["name"]
        offset = page["next_offset"]
    raise ValueError(f"Project resource {resource} not found")


def uniform_grid(analysis):
    """The Deck Inspector can adopt a prediction with exactly one tempo segment."""
    if analysis["readiness"] != "predicted_grid" or analysis["total_segments"] != 1:
        return None
    segment = analysis["segments"][0]
    return {"anchor_seconds": segment["first_seconds"], "bpm": segment["bpm"],
            "meter": segment["meter"], "downbeat_phase": segment["downbeat_phase"]}


def load_track(project, media, deck, resource):
    status = project.status({})
    root = status["root"]
    name = resource_name(project, status["current"], resource)
    analysis = media.analyzeBeats({"epoch": status["current"]["epoch"],
                                   "resource": resource})["data"]
    # The analysis may have waited across other edits: prepare at the current revision.
    base = project.status({})["current"]
    sources = project.read({"base": base, "object": root, "query": "rudiment-node",
                            "arguments": {"id": deck, "part": {"type": "sources"}}})
    track = next(item for item in sources["value"]["items"] if item["slot"] == "track")
    target = {"type": "object", "id": root}
    edits = [{"type": "command", "target": target, "command": "import-rudiment-audio",
              "arguments": {"target": track["import_target"], "files": [{
                  "resource": resource, "name": name,
                  "duration_seconds": analysis["duration_seconds"]}]}}]
    grid = uniform_grid(analysis)
    if grid is not None:
        edits.append({"type": "command", "target": target, "command": "edit-rudiment-node",
                      "arguments": {"id": deck, "edit": {"op": "grid", "slot": "track",
                                                         "grid": grid}}})
    prepared = project.prepare({"label": f"Load {name}", "base": base, "edits": edits})
    applied = project.apply({"ticket": prepared["ticket"]})
    return {"applied": applied, "name": name, "grid": grid,
            "duration_seconds": analysis["duration_seconds"],
            "readiness": analysis["readiness"], "detected_bpm": analysis["detected_bpm"]}
