#!/usr/bin/env python3
"""Failed Chamfer stays visible as stale and can be suppressed or removed."""

from pathlib import Path
import tempfile

from edge_checks import absent, event, item, key, run, tap


def set_width(t):
    return [tap(t, 'model-parameter-width'), key(t+.10, 'a', cmd=True),
            event(t+.20, 'paste', text='1'), key(t+.36, 'Enter')]


def text(tree, fragment):
    return any(fragment in (e.get('text') or '') for e in tree)


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    board = tmp / 'recovery.scadence'
    source = Path('examples/chamfer-box.scadence').read_text().replace(
        'const width = 30;', 'const width = parameter(30);')
    board.write_text(source)
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(board))]
    failure = start + [tap(1.02, 'model-parameters-toggle')] + set_width(1.40) + [
        tap(2.42, 'model-history-toggle'), tap(2.78, 'history-body-eased')]
    broken = run(tmp, 'broken-with-last-good', failure + [tap(3.14, 'history-retry-preview')], 3.84)
    assert board.read_text() == source  # Retry doesn't save the parameter edit.
    assert item(broken, 'model-history-toggle')['label'] == 'History · Model error'
    assert item(broken, 'history-body-eased-error')
    assert text(broken, 'Last good preview (stale)')
    assert item(broken, 'history-suppress-step') and item(broken, 'history-remove-step')

    # Correcting the source must replace the stale preview automatically;
    # neither Save nor Retry is needed after a valid edit.
    repaired = run(tmp, 'repair-without-saving', failure + [key(3.57, 'z', cmd=True)], 4.68)
    assert absent(repaired, 'history-body-eased-error')
    assert item(repaired, 'model-history-toggle')['label'] == 'History'
    assert text(repaired, 'Rendered ') and not text(repaired, 'Last good preview (stale)')
    assert board.read_text() == source

    save = [dict(t=4.46, menu='file-save')]
    suppressed = run(tmp, 'suppress', failure + [tap(3.60, 'history-suppress-step')] + save, 5.12)
    assert absent(suppressed, 'history-body-eased-error')
    assert text(suppressed, 'Rendered ') and not text(suppressed, 'Last good preview (stale)')
    persisted = board.read_text()
    assert 'suppress(chamfer(block,' in persisted, persisted

    reopen = start + [tap(1.02, 'model-history-toggle'), tap(1.35, 'history-body-eased')]
    resumed = run(tmp, 'resume', reopen + [tap(1.77, 'history-suppress-step')], 2.73)
    assert item(resumed, 'history-body-eased-error') and text(resumed, 'Last good preview (stale)')
    assert board.read_text() == persisted
    removed = run(tmp, 'remove', reopen + [tap(1.78, 'history-remove-step'),
                  dict(t=2.51, menu='file-save')], 3.10)
    assert absent(removed, 'history-body-eased') and text(removed, 'Rendered ')
    assert 'chamfer(block,' not in board.read_text()

print('History recovery: red indicators, stale body, suppress/save/reopen, resume, and remove')
