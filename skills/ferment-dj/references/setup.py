"""Ferment DJ setup helpers. Paste this whole file at the top of a Python
project_script BODY, then call the helpers, for example:

    dj = find_dj(project)
    return complete_setup(project, dj, headphones=False)

Module and composition IDs are integers inside commands; the object ID and
revisions are the values returned by project.status. Budget: find_dj makes
4 calls plus one per Rudiment node, complete_setup at most 7 more.
"""
DECK = "ferment.dj.deck"
MIXER = "ferment.dj.mixer"
RUDIMENT = "ferment.rudiment.module"
OUTPUT = "ferment.audio.output"


def find_dj(project):
    """Root-composition Decks, Mixers, audio outputs and routes at one revision."""
    status = project.status({})
    base, root = status["current"], status["root"]

    def read(query, arguments):
        return project.read({"base": base, "object": root, "query": query,
                             "arguments": arguments})["value"]

    def entities(kind):
        items, offset = [], 0
        while offset is not None:
            page = read("entities", {"kind": kind, "offset": offset, "limit": 32})
            items += page["items"]
            offset = page["next_offset"]
        return items

    composition = read("overview", {})["root"]
    dj = {"base": base, "root": root, "composition": composition,
          "decks": [], "mixers": [], "outputs": [], "routes": []}
    for item in entities("modules"):
        value = item["value"]
        if value["composition"] != composition:
            continue
        kind = value.get("payload_type", {}).get("kind")
        group = "outputs" if kind == OUTPUT else None
        if kind == RUDIMENT:
            module = read("rudiment-node", {"id": item["id"]}).get("module", {})
            group = {DECK: "decks", MIXER: "mixers"}.get(module.get("id"))
        if group:
            dj[group].append({"id": item["id"], "name": value["name"],
                              "position": value["position"]})
    dj["routes"] = [item["value"] for item in entities("connections")]
    return dj


def dj_declarations(project, epoch):
    """Installed Deck and Mixer declarations, preferring the enabled, newest build."""
    found, offset = {}, 0
    while offset is not None:
        page = project.rudimentModules({"epoch": epoch, "query": "ferment.dj",
                                        "offset": offset, "limit": 8})
        if not page["initialized"]:
            raise ValueError("Rudiment packages are still loading; try again shortly")
        for item in page["items"]:
            release = item["pin"]["version"].split("+")[0].split("-")[0]
            rank = (item["state"]["status"] == "enabled",
                    [int(part) for part in release.split(".")])
            if item["module"]["id"] not in found or rank > found[item["module"]["id"]][0]:
                found[item["module"]["id"]] = (rank, item)
        offset = page["next_offset"]
    if DECK not in found or MIXER not in found:
        raise ValueError("Ferment DJ is not installed: ask the user to install it in Rudiments")
    return {module: item for module, (_, item) in found.items()}


def link(source, source_port, target, target_port):
    return {"Connect": {"from": {"module": source, "port": source_port},
                        "to": {"module": target, "port": target_port}}}


def complete_setup(project, dj, headphones=False):
    """Create missing Decks, Mixer and outputs, then wire them: at most two Undo steps."""
    catalog = {}
    target = {"type": "object", "id": dj["root"]}

    def command(name, arguments):
        return {"type": "command", "target": target, "command": name, "arguments": arguments}

    def apply(label, base, edits):
        prepared = project.prepare({"label": label, "base": base, "edits": edits})
        return project.apply({"ticket": prepared["ticket"]})["current"]

    def rudiment(name, module, position):
        if not catalog:
            catalog.update(dj_declarations(project, dj["base"]["epoch"]))
        return command("add-rudiment-node", {
            "composition": dj["composition"], "name": name, "position": position,
            "pin": catalog[module]["pin"], "module": catalog[module]["module"]})

    def routed(module, port, side):
        return any(route[side]["module"] == module and route[side]["port"] == port
                   for route in dj["routes"])

    if dj["decks"]:
        x, y = dj["decks"][0]["position"]
    elif dj["mixers"]:
        x, y = dj["mixers"][0]["position"]
        x -= 700
    else:
        x, y = 0, 0
    new = [(name, rudiment(name, DECK, [x, y + 420 * index]))
           for index, name in enumerate(["Deck A", "Deck B"]) if index >= len(dj["decks"])]
    mixer = dj["mixers"][0] if dj["mixers"] else None
    if mixer is None:
        new.append(("Mixer", rudiment("Mixer", MIXER, [x + 700, y])))
    mx, my = mixer["position"] if mixer else (x + 700, y)
    outputs = [("Master out", "master", 0)]
    if headphones:
        outputs.append(("Headphones out", "cue", 2))
    for index, (name, port, channel) in enumerate(outputs):
        if mixer is None or not routed(mixer["id"], port, "from"):
            new.append((name, command("add-audio-output", {
                "composition": dj["composition"], "name": name,
                "position": [mx + 640, my + 220 * index],
                "output": {"first_channel": channel, "channels": 2}})))
    base = dj["base"]
    created = {}
    if new:
        base = apply("Add DJ setup", base, [edit for _, edit in new])
        wanted = {name for name, _ in new}
        offset = 0
        while offset is not None:
            page = project.read({"base": base, "object": dj["root"], "query": "entities",
                                 "arguments": {"kind": "modules", "offset": offset,
                                               "limit": 32}})["value"]
            for item in page["items"]:
                name = item["value"]["name"]
                if name in wanted:
                    # IDs only grow, so the largest ID with this name is the new node.
                    created[name] = max(created.get(name, 0), item["id"])
            offset = page["next_offset"]
    decks = [deck["id"] for deck in dj["decks"][:2]]
    decks += [created[name] for name in ["Deck A", "Deck B"] if name in created]
    mixer_id = mixer["id"] if mixer else created["Mixer"]
    links = [link(deck, "audio", mixer_id, port) for deck, port in zip(decks, ["a", "b"])
             if not routed(deck, "audio", "from") and not routed(mixer_id, port, "to")]
    links += [link(mixer_id, port, created[name], "in")
              for name, port, _ in outputs if name in created]
    if links:
        base = apply("Wire DJ setup", base, [command("apply-edits", {"edits": links})])
    return {"decks": decks, "mixer": mixer_id, "created": created, "links": links,
            "package": catalog[DECK]["state"] if catalog else None, "current": base}
