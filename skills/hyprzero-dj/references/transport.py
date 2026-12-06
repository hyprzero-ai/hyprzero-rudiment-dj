"""HyprZero DJ runtime helpers (Full access). Paste this file at the top of a
Python project_script BODY, then call, for example:

    return deck_command(project, deck, {"op": "play"})

deck is the integer module ID of a Deck; deck_state also reads a Mixer's
meters. Runtime commands are transient: no document edit, Save or Undo.
Budget: deck_state 3 calls, deck_command at most 16.
"""
import time


def instance(project, module):
    status = project.status({})
    reply = project.read({"base": status["current"], "object": status["root"],
                          "query": "overview", "arguments": {}})
    return {"base": status["current"], "object": status["root"],
            "object_revision": reply["object_revision"], "module": str(module)}


def deck_state(project, module):
    """Delivered runtime state: instance, performance (MASTER/SYNC) and meters."""
    return project.instanceRuntime(instance(project, module))


def deck_command(project, deck, command, polls=10):
    """Queue one Deck command and return its receipt outcome and runtime state."""
    target = instance(project, deck)
    view = project.instanceRuntime(target)
    if view["fence"] is None or view["instance"] is None:
        return {"queued": False, "runtime": view}
    ticket = project.instanceTransport({"instance": target, "fence": view["fence"],
                                        "command": command})
    operation = {"epoch": target["base"]["epoch"], "ticket": ticket}
    for _ in range(polls):
        outcome = project.instanceOperation(operation)
        if outcome["status"] != "pending":
            project.releaseInstanceOperation(operation)
            return {"queued": True, "outcome": outcome,
                    "runtime": project.instanceRuntime(target)}
        time.sleep(0.05)
    # Releasing a pending receipt would cancel the command: poll it in a later
    # script with instanceOperation, then releaseInstanceOperation.
    return {"queued": True, "outcome": outcome, "operation": operation}
