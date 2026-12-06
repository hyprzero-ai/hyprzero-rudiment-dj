"""Run these helpers inside a Python project_script with project edit access."""


def insert_dj(project):
    """Create one new independent console with its default layout in one Undo step."""
    base = project.status({})["current"]
    page = project.templates({"epoch": base["epoch"], "request": {
        "query": "HyprZero DJ", "kind": "workflow", "fragments": True, "limit": 100}})
    entry = next((e for e in page["entries"] if e["name"] == "HyprZero DJ"
                  and e["id"].startswith("rudiment-")), None)
    if entry is None:
        raise ValueError("Enable HyprZero DJ in Rudiments and refresh Templates")
    return project.templateCommand({"epoch": base["epoch"], "request": {
        "action": "use", "expected": base, "id": entry["id"]}})


def set_decks(project, mixer, count):
    """Use the selected mixer's node ID. C and D retain their wiring and state."""
    if count not in (2, 4):
        raise ValueError("Choose 2 or 4 decks")
    base = project.status({})["current"]
    return project.templateCommand({"epoch": base["epoch"], "request": {
        "action": "configure", "expected": base, "template": "dj",
        "node": int(mixer), "expanded": count == 4}})
