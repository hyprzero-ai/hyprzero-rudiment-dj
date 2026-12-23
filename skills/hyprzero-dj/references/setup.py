"""Run these helpers inside a Python project_script with project edit access."""


def insert_dj(project):
    """Create one new independent console with its default layout in one Undo step."""
    base = project.status({})["current"]
    request = {"query": "HyprZero DJ", "kind": "workflow", "fragments": True, "offset": 0}
    while request["offset"] is not None:
        page = project.templates({"epoch": base["epoch"], "request": request})
        for entry in page["items"]:
            if entry["name"] == "HyprZero DJ" and entry["id"].startswith("rudiment-"):
                return project.templateCommand({"epoch": base["epoch"], "request": {
                    "action": "use", "expected": base, "id": entry["id"]}})
        request["offset"] = page["next_offset"]
    raise ValueError("Enable HyprZero DJ in Rudiments and refresh Templates")


def set_decks(project, mixer, count):
    """Use the selected mixer's node ID. C and D retain their wiring and state."""
    if count not in (2, 4):
        raise ValueError("Choose 2 or 4 decks")
    base = project.status({})["current"]
    return project.templateCommand({"epoch": base["epoch"], "request": {
        "action": "configure", "expected": base, "template": "dj",
        "node": mixer, "expanded": count == 4}})
