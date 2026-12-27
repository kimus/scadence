## 1. Source and Geometry

- [x] 1.1 Add Move Face parsing, stable logical selectors, distance editing, and one History output retaining the body ID. Test round-trip and unchanged legacy Extrude Face lowering.
- [x] 1.2 Resolve signed moves to rectangular extents and caps for box and sketch-extruded inputs. Test single-side anchoring, two opposing sides moving by the requested amount each, two perpendicular sides, and thickness collapse.
- [x] 1.3 Add resolved offsets for keyed rounded rectangles and slots (positive profiles and supported through-openings). Test fixed corner radii, slot length edits with fixed radius, tangent ends after slot-width edits, and unchanged geometry outside a moved slot.
- [x] 1.4 Replay supported existing finishes on the resized body in source order without changing their amount expressions. Test the slotted-block outer bevels and lip bevel on top, bottom, outer-wall, inner-wall, and rounded-end edits; verify unsupported or overflowing treatments report the failing reference.
- [x] 1.5 Carry an unambiguous supported face attachment with the resized face without stretching its sketch. Test its local dimensions, unchanged historical references, and a rejected dependency cycle.

## 2. Viewport and History

- [x] 2.1 Resolve flat and rounded picks to the underlying supported extent or slot handle. Distinguish slot length and width axes; present a choice when a corner cannot be resolved by its drag direction.
- [x] 2.2 Default supported solid drags to Move Face, keeping explicit Extrude Face and sketch-region Extrude available. Reuse shared numeric controls, face repicking, keyboard confirmation, and paced previews without committing stale, invalid, or canceled drafts.
- [x] 2.3 Show one editable move in History. Include useful diagnostic text for a collapsed outline, closed or crossing opening, ambiguous reference, or finish that cannot be replayed.

## 3. Acceptance

- [x] 3.1 Create a tracked fixture with a rectangular slotted block, outer finishes and a slot-lip finish, plus a raised slot and a rounded rectangle. Add native tests for each agreed handle and axis, including one opposite pair; compare actual extents, opening dimensions, and finish geometry, not only generated source.
- [x] 3.2 Verify typed and dragged edits, cancel, one Undo, save/reopen, compatible upstream dimension changes, and unchanged driving sketch expressions. Run `just check`, the Move Face native tests, and existing Extrude, rim, attachment, and History recovery checks.
- [x] 3.3 Document Move Face versus Extrude Face and the opposite-side/center anchoring rules and limits.
