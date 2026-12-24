#!/usr/bin/env python3
"""Run from the repo root after `cargo build -p scadence` (macOS)."""

import json
from pathlib import Path
import subprocess
import tempfile

from edge_checks import orthographic_fixture


def event(t, kind, **kwargs):
    return dict(t=t, type=kind, **kwargs)


def tap(t, key):
    return event(t, "tap", key=key)


def context_click(t, key):
    return [event(t, "down", key=key, button="secondary"),
            event(t + .06, "up", key=key, button="secondary")]


def property_edit(t, key, value, blur_to=None):
    commit = tap(t + .30, blur_to) if blur_to else event(t + .30, "key", name="Enter")
    return [tap(t, key), event(t + .09, "key", name="a", cmd=True),
            event(t + .16, "paste", text=value), commit]


def menu(t, key):
    return dict(t=t, menu=key)


def replace(t, key, value):
    return [dict(t=t, focus_key=key), event(t + .09, "key", name="a", cmd=True),
            event(t + .16, "paste", text=value)]


def field(t, value):
    return replace(t, "input", value) + [tap(t + .30, "model-field-apply")]


def run(tmp, name, steps, seconds, snap=None):
    script = tmp / f"{name}.json"
    tree = tmp / f"{name}.tree"
    script.write_text(json.dumps(orthographic_fixture(steps)))
    cmd = ["target/debug/scadence", "--script", str(script), "--realtime", "--frames",
           str(int(seconds * 60)), "--tree", str(tree)]
    if snap:
        cmd += ["--snap", snap]
    result = subprocess.run(cmd, capture_output=True, timeout=24)
    assert result.returncode == 0, result.stderr.decode()
    return json.loads(tree.read_text())["elements"]


def by_key(elements, key):
    return next(e for e in elements if e.get("key") == key)


def input_value(elements, key):
    path = by_key(elements, key)["path"] + "/value/input"
    return next(e["text"] for e in elements if e["path"] == path)


def has_text(elements, value):
    return any(value in (e.get("text") or "") for e in elements)


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    model = tmp / "plate.scadence"
    create = [menu(.15, "file-new"), tap(.45, "model-sketch"), tap(.68, "sketch-plane-xy"),
              tap(.86, "model-rectangle"), event(1.02, "tap", x=660, y=540),
              event(1.19, "key", name="Tab"), event(1.28, "paste", text="20"),
              event(1.37, "key", name="Tab"), event(1.47, "paste", text="30"),
              event(1.58, "key", name="Enter"), tap(1.83, "sketch-exit"),
              tap(2.08, "model-extrude"), event(2.48, "key", name="Enter")]
    create += [tap(2.74, "history-extrusion")] + property_edit(2.95, "history-distance", "20 / 2") + [tap(3.43, "history-sketch")]
    create += property_edit(3.65, "history-width", "40", blur_to="history-extrusion")
    create += context_click(4.4, "model-item-body") + [tap(4.68, "item-menu-rename")] + field(4.9, "Test Plate")
    create += [tap(5.45, "model-item-eye-body"), tap(5.68, "model-item-eye-sketch"),
               menu(5.95, "file-save"), event(6.18, "file-dialog", path=str(model))]
    hidden = run(tmp, "create", create, 6.85)
    assert by_key(hidden, "model-item-eye-body")["label"] == "Show Test Plate"
    assert by_key(hidden, "model-item-eye-sketch")["label"] == "Show Sketch 01"
    assert not any(e.get("key") == "history-width" for e in hidden)
    assert by_key(hidden, "history-distance")
    assert by_key(hidden, "history-extrusion")["label"].startswith("Extrude ·")
    assert has_text(hidden, "Rendered 12 triangles")
    saved = model.read_text()
    assert 'view({ items:' in saved
    assert 'body_1: { name: "Test Plate", visible: false }' in saved
    assert 'sketch_1: { visible: false }' in saved
    assert "size: [40, 30]" in saved and "distance: 20 / 2" in saved
    assert "const body_1 = extrude(sketch_1," in saved
    assert "result:" not in saved
    assert saved.index("const body_1 = extrude") < saved.index("view(")
    legacy = tmp / "old.scadx"
    legacy.write_text("// scadence:1\nheight = 20;\n")
    legacy_tab = run(tmp, "legacy-is-text", [menu(.15, "file-open"),
                     event(.35, "file-dialog", path=str(legacy))], 1.4)
    assert by_key(legacy_tab, "source-editor")
    assert not any(e.get("key") == "preview-surface" for e in legacy_tab)

    open_steps = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(model))]
    edited = saved.replace("// scadence-model:1\n", "// scadence-model:1\nconst height = 30;\n", 1)
    edited = edited.replace("distance: 20 / 2", "distance: height / 2", 1)
    write = [tap(.75, "model-code")] + replace(1, "source-editor", edited) + [menu(1.45, "file-save")]
    native = run(tmp, "edit", open_steps + write, 2.2)
    assert model.read_text() == edited and has_text(native, "Rendered 12 triangles")
    code_width = by_key(native, "editor-slot")["rect"][2]
    preview_width = by_key(native, "preview-surface")["rect"][2]
    assert abs(code_width / (code_width + preview_width) - 1 / 3) < 0.015
    reopen = run(tmp, "reopen", open_steps + [tap(.85, "model-history-toggle"), tap(1.12, "history-extrusion")], 1.8,
                 "target/visual-modeling.png")
    assert by_key(reopen, "model-item-body")["label"] == "Test Plate"
    assert by_key(reopen, "model-item-eye-body")["label"] == "Show Test Plate"
    assert by_key(reopen, "model-item-eye-sketch")["label"] == "Show Sketch 01"
    assert any(e.get("text") == "height / 2" and "/history-distance/" in e.get("path", "") for e in reopen)
    assert has_text(reopen, "New Body") and by_key(reopen, "history-result")
    assert not any(e.get("key") == "history-name" for e in reopen)
    assert has_text(reopen, "Rendered 12 triangles")
    assert by_key(reopen, "model-items-group-body")["rect"][1] < by_key(reopen, "model-items-group-sketch")["rect"][1]
    folded = run(tmp, "fold-bodies", open_steps + [tap(.85, "model-items-group-body")], 1.65)
    assert not any(e.get("key") == "model-item-body" for e in folded)
    assert by_key(folded, "model-item-sketch")["label"] == "Sketch 01"

    broken = edited.replace("height / 2", "(")
    invalid = [tap(.75, "model-code")] + replace(1, "source-editor", broken)
    bad = run(tmp, "invalid", open_steps + invalid, 2)
    assert has_text(bad, "Last good preview (stale)") and has_text(bad, "Render failed")
    recovered = run(tmp, "recover", open_steps + invalid + replace(1.85, "source-editor", edited), 2.8)
    assert not has_text(recovered, "Last good preview (stale)") and has_text(recovered, "Rendered 12 triangles")
    assert model.read_text() == edited

    blocked = run(tmp, "blocked-delete", open_steps + context_click(.85, "model-item-sketch")
                  + [tap(1.12, "item-menu-delete")], 1.85)
    assert has_text(blocked, "This sketch drives Test Plate")
    assert by_key(blocked, "model-item-body")["label"] == "Test Plate"
    deleted = run(tmp, "delete", open_steps + context_click(.85, "model-item-body")
                  + [tap(1.12, "item-menu-delete")], 1.85)
    assert not any(e.get("key") == "model-item-body" for e in deleted)
    assert by_key(deleted, "model-item-sketch")["label"] == "Sketch 01"
    closed = run(tmp, "close-drawers", open_steps + [tap(.77, "model-history-toggle"),
                 tap(1.02, "model-history-close"), tap(1.27, "model-items-close")], 1.95)
    assert not any(e.get("key") in ("model-items", "model-history") for e in closed)
    assert by_key(closed, "preview-surface")["rect"] == by_key(reopen, "preview-surface")["rect"]
    assert "/model-left-overlay/" in by_key(closed, "model-code")["path"]

    run(tmp, "show-and-save", open_steps + context_click(.85, "model-item-sketch")
        + [tap(1.12, "item-menu-visibility"), tap(1.38, "model-item-eye-body"),
           menu(1.75, "file-save")], 2.3)
    shown = run(tmp, "reopen-shown", open_steps, 1.65)
    shown_source = model.read_text()
    assert "visible:" not in shown_source
    assert 'body_1: { name: "Test Plate" }' in shown_source and "sketch_1:" not in shown_source
    assert by_key(shown, "model-item-eye-body")["label"] == "Hide Test Plate"
    assert by_key(shown, "model-item-eye-sketch")["label"] == "Hide Sketch 01"

    multi = tmp / "multi.scadence"
    multi.write_text(Path(".data/example/visual-plate.scadence").read_text())
    start_multi = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(multi))]
    box = [tap(.64, "model-solids"), tap(.79, "model-box"), event(.96, "tap", x=915, y=495),
           tap(1.23, "model-history-toggle"), tap(1.48, "history-body-body_2")]
    box += property_edit(1.65, "history-width-body_2", "18")
    box += context_click(2.2, "model-item-body_2") + [tap(2.48, "item-menu-rename")] + field(2.7, "Fixture")
    box += [tap(3.2, "model-item-eye-body_2"), menu(3.55, "file-save")]
    run(tmp, "add-box", start_multi + box, 4.2)
    reopened_multi = run(tmp, "reopen-two-bodies", start_multi, 1.6)
    assert by_key(reopened_multi, "model-item-body")["label"] == "Base plate"
    assert by_key(reopened_multi, "model-item-body_2")["label"] == "Fixture"
    assert by_key(reopened_multi, "model-item-eye-body")["label"] == "Hide Base plate"
    assert by_key(reopened_multi, "model-item-eye-body_2")["label"] == "Show Fixture"
    assert has_text(reopened_multi, "Rendered 24 triangles")
    assert "const body_2 = box(" in multi.read_text() and "size: [18, 12, 10]" in multi.read_text()
    assert 'body_2: { name: "Fixture", visible: false }' in multi.read_text()

    split_path = tmp / "split.scadence"
    pre_split = Path(".data/example/split-plate.scadence").read_text().split("const { negative:", 1)[0]
    split_path.write_text(pre_split + 'view({ items: { body_1: { name: "Plate" }, fixture: { name: "Fixture" } } });\n')
    start_split = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(split_path))]
    select_split = [tap(.75, "model-item-body"), tap(1.05, "model-split")]
    world = run(tmp, "world-split", start_split + select_split + [tap(1.35, "model-split-world")], 2.1)
    assert by_key(world, "history-split-negative_1")["label"].startswith("Split ·")
    assert not has_text(world, "Cutting plane · World")
    assert by_key(world, "model-item-positive_1")["label"] == "Plate"
    assert by_key(world, "model-item-body")["label"] == "Plate"
    face = select_split + [tap(1.35, "model-split-face-fixture")]
    face += context_click(1.95, "model-item-positive_1") + [tap(2.23, "item-menu-rename")] + field(2.46, "Upper plate")
    face += [tap(2.97, "model-item-eye-positive_1"), menu(3.3, "file-save")]
    cut = run(tmp, "face-split", start_split + face, 3.95)
    assert by_key(cut, "history-split-negative_1")["label"].startswith("Split ·")
    assert by_key(cut, "model-item-body")["label"] == "Plate"
    source = split_path.read_text()
    assert 'split(body_1, fixture.face("top"), { keepTargetId: true })' in source
    assert 'positive_1: { name: "Upper plate", visible: false }' in source
    reopened_split = run(tmp, "reopen-split", start_split, 1.65)
    assert by_key(reopened_split, "model-item-eye-positive_1")["label"] == "Show Upper plate"
    assert by_key(reopened_split, "model-item-eye-body")["label"] == "Hide Plate"
    assert by_key(reopened_split, "model-item-fixture")["label"] == "Fixture"
    moved = source.replace("const fixtureHeight = 4;", "const fixtureHeight = 6;")
    edit_split = [tap(.75, "model-code")] + replace(1, "source-editor", moved)
    updated = run(tmp, "move-fixture", start_split + edit_split, 2.0)
    assert not has_text(updated, "Render failed") and by_key(updated, "model-item-positive_1")["label"] == "Upper plate"
    missed = moved.replace("const fixtureHeight = 6;", "const fixtureHeight = 20;")
    bad_split = run(tmp, "missed-split", start_split + edit_split + replace(1.85, "source-editor", missed)
                    + [tap(2.27, "render-log-toggle")], 2.95)
    assert has_text(bad_split, "Last good preview (stale)") and has_text(bad_split, "no longer crosses")

    pocket_path = tmp / "pocket.scadence"
    before_cut = Path(".data/example/subtract-pocket.scadence").read_text().split("const { result:", 1)[0]
    pocket_path.write_text(before_cut + 'view({ items: { body_1: { name: "Plate" }, cutter: { name: "Pocket cutter" } } });\n')
    start_pocket = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(pocket_path))]
    subtract = [tap(.75, "model-item-body"), tap(1.05, "model-subtract"),
                tap(1.3, "model-subtract-keep"), tap(1.58, "model-subtract-cutter-cutter")]
    subtract += context_click(2.14, "model-item-removed_1") + [tap(2.40, "item-menu-rename")] + field(2.63, "Pocket offcut")
    subtract += [tap(3.14, "model-item-eye-removed_1"), menu(3.43, "file-save")]
    pocket = run(tmp, "subtract-pocket", start_pocket + subtract, 4.05)
    assert by_key(pocket, "history-subtract-result_1")["label"].startswith("Subtract ·")
    assert not has_text(pocket, "Cutter · Pocket cutter")
    source = pocket_path.read_text()
    assert 'subtract(body_1, cutter, { keepRemoved: true })' in source
    assert 'removed_1: { name: "Pocket offcut", visible: false }' in source
    resized = source.replace("const pocketWidth = 15;", "const pocketWidth = 20;")
    run(tmp, "resize-pocket-cutter", start_pocket + [tap(.75, "model-code")]
        + replace(1, "source-editor", resized) + [menu(1.55, "file-save")], 2.2)
    reopened_pocket = run(tmp, "reopen-pocket", start_pocket, 1.65)
    assert pocket_path.read_text() == resized and not has_text(reopened_pocket, "Render failed")
    assert by_key(reopened_pocket, "model-item-body")["label"] == "Plate"
    assert by_key(reopened_pocket, "model-item-cutter")["label"] == "Pocket cutter"
    assert by_key(reopened_pocket, "model-item-eye-removed_1")["label"] == "Show Pocket offcut"

    overlap_path = tmp / "overlap.scadence"
    before_intersect = Path(".data/example/intersect-overlap.scadence").read_text().split("const { result:", 1)[0]
    overlap_path.write_text(before_intersect + 'view({ items: { body_1: { name: "Plate" }, cutter: { name: "Cutter" } } });\n')
    start_overlap = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(overlap_path))]
    intersect = [tap(.75, "model-item-body"), tap(1.05, "model-intersect"),
                 tap(1.3, "model-intersect-keep"), tap(1.58, "model-intersect-cutter-cutter"),
                 tap(2.15, "model-item-eye-removed_1"), menu(2.45, "file-save")]
    overlap = run(tmp, "intersect-bodies", start_overlap + intersect, 3.05)
    assert by_key(overlap, "history-intersect-result_1")["label"].startswith("Intersect ·")
    assert not has_text(overlap, "Keep Removed · On")
    overlap_source = overlap_path.read_text()
    assert 'intersect(body_1, cutter, { keepRemoved: true })' in overlap_source
    reopened_overlap = run(tmp, "reopen-overlap", start_overlap, 1.65)
    assert by_key(reopened_overlap, "model-item-body")["label"] == "Plate"
    assert by_key(reopened_overlap, "model-item-cutter")["label"] == "Cutter"
    assert by_key(reopened_overlap, "model-item-eye-removed_1")["label"] == "Show Plate"
    missed_overlap = overlap_source.replace("at: [20, 10, 6]", "at: [80, 10, 6]")
    stale_overlap = run(tmp, "empty-intersection", start_overlap + [tap(.75, "model-code")]
        + replace(1, "source-editor", missed_overlap) + [tap(1.65, "render-log-toggle")], 2.45)
    assert has_text(stale_overlap, "Last good preview (stale)") and has_text(stale_overlap, "bodies do not overlap")

    pegboard_path = tmp / "pegboard.scadence"
    pegboard_source = Path(".data/example/skadis-pegboard.scadence").read_text()
    pegboard_path.write_text(pegboard_source)
    open_pegboard = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(pegboard_path))]
    wider_pegboard = pegboard_source.replace("holes_x = parameter(5,", "holes_x = parameter(6,")
    show_inputs = open_pegboard + [tap(1.05, "model-parameters-toggle")]
    columns = "model-parameter-holes_x"
    rows = "model-parameter-holes_y"
    error = "model-parameter-error-holes_x"
    def rendered_status(elements):
        return next(e["text"] for e in elements if (e.get("text") or "").startswith("Rendered "))

    for value, message in [("5.5", "declared step"), ("21", "above the maximum")]:
        rejected = run(tmp, f"reject-{value}", show_inputs + property_edit(1.35, columns, value)
                       + [menu(2.05, "file-save")], 2.6)
        assert message in by_key(rejected, error)["text"]
        assert pegboard_path.read_text() == pegboard_source
        assert has_text(rejected, "Rendered") and not has_text(rejected, "Render failed")

    canceled = run(tmp, "cancel-parameter", show_inputs + replace(1.35, columns, "6")
                   + [event(1.72, "key", name="Escape"), tap(1.95, rows), menu(2.15, "file-save")], 2.7)
    assert input_value(canceled, columns) == "5"
    assert pegboard_path.read_text() == pegboard_source

    undo = event(2.3, "key", name="z", cmd=True)
    redo = event(3.0, "key", name="z", cmd=True, shift=True)
    edit_columns = property_edit(1.35, columns, "6", blur_to=rows) + [tap(1.97, "preview-fit")]
    undone = run(tmp, "undo-parameter", show_inputs + edit_columns + [undo, menu(2.85, "file-save")], 3.35)
    assert input_value(undone, columns) == "5"
    assert pegboard_path.read_text() == pegboard_source
    assert has_text(undone, "Rendered") and not has_text(undone, "Render failed")

    pegboard = run(tmp, "resize-pegboard", show_inputs + edit_columns
                   + [undo, redo] + property_edit(3.35, columns, "6.0")
                   + [menu(4.0, "file-save")], 4.45)
    assert input_value(pegboard, columns) == "6"
    assert input_value(pegboard, rows) == "5"
    assert not any(e.get("key") == "source-editor" for e in pegboard)
    assert pegboard_path.read_text() == wider_pegboard
    assert rendered_status(pegboard) != rendered_status(undone)
    assert not has_text(pegboard, "Render failed")

    reopened_inputs = run(tmp, "reopen-parameters", show_inputs, 1.8)
    assert input_value(reopened_inputs, columns) == "6"
    assert rendered_status(reopened_inputs) == rendered_status(pegboard)
    assert not has_text(reopened_inputs, "Render failed")
    label = next(e for e in reopened_inputs if e.get("text") == "Slots per row")
    help_text = next(e for e in reopened_inputs if e.get("text") == "1–20 slots per row")
    control = by_key(reopened_inputs, columns)
    field_x, field_y, field_w, field_h = control["rect"]
    label_x, label_y, label_w, label_h = label["rect"]
    help_x, help_y, help_w, _ = help_text["rect"]
    assert label_x < field_x and abs(label_w - field_w) < 1
    assert abs(label_y + label_h / 2 - field_y - field_h / 2) < 1
    assert help_y >= field_y + field_h and abs(help_x - label_x) < 1
    assert abs(help_x + help_w - field_x - field_w) < 1
    assert help_text["textStyle"]["size"] < label["textStyle"]["size"]
    for direction in ("down", "up"):
        x, y, w, h = by_key(reopened_inputs, f"model-parameter-{direction}-holes_x")["rect"]
        assert field_x <= x and x + w <= field_x + field_w
        assert field_y <= y and y + h <= field_y + field_h

    increment = tap(1.42, "model-parameter-up-holes_x")
    decrement = tap(1.42, "model-parameter-down-holes_x")
    stepped = run(tmp, "step-up-parameter", show_inputs + [increment, menu(2.07, "file-save")], 2.45)
    seven = wider_pegboard.replace("holes_x = parameter(6,", "holes_x = parameter(7,")
    assert input_value(stepped, columns) == "7" and pegboard_path.read_text() == seven
    undone_step = run(tmp, "undo-parameter-step", show_inputs + [
        decrement, event(1.94, "key", name="z", cmd=True), menu(2.5, "file-save")], 2.85)
    assert input_value(undone_step, columns) == "7" and pegboard_path.read_text() == seven
    stepped_down = run(tmp, "step-down-parameter", show_inputs + [decrement, menu(2.07, "file-save")], 2.45)
    assert input_value(stepped_down, columns) == "6" and pegboard_path.read_text() == wider_pegboard
    reopened_pegboard = run(tmp, "reopen-pegboard", open_pegboard + [tap(1.05, "model-history-toggle")], 2.1)
    assert has_text(reopened_pegboard, "Rendered") and not has_text(reopened_pegboard, "Render failed")
    assert by_key(reopened_pegboard, "model-item-panel")["label"] == "SKÅDIS-style pegboard"
    assert by_key(reopened_pegboard, "model-item-eye-shiftedRows")["label"] == "Show Shifted slot cutters"
    assert by_key(reopened_pegboard, "model-item-eye-unshiftedRows")["label"] == "Show Unshifted slot cutters"
    for key in ["history-sketch", "history-sketch-shiftedSlot", "history-sketch-unshiftedSlot",
                "history-body-panel", "history-body-shiftedRows", "history-body-unshiftedRows",
                "history-subtract-firstCut", "history-subtract-board"]:
        assert by_key(reopened_pegboard, key)

print("Visual modeling: draw, extrude, edit, reopen; Box, Split, Subtract, Intersect, and the patterned SKÅDIS-style pegboard")
