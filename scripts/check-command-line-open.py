#!/usr/bin/env python3
"""Check startup routing after cargo build -p scadence."""

import json
from pathlib import Path
import subprocess
import tempfile


with tempfile.TemporaryDirectory() as directory:
    work = Path(directory)
    tree = work / 'tree.json'

    def launch(*args):
        subprocess.run(['target/debug/scadence', *args, '--tree', str(tree)],
                       check=True, capture_output=True, timeout=30)
        return json.loads(tree.read_text())['elements']

    opened = launch('examples/pegboard-finished.scadence', '--realtime', '--frames', '720')
    assert any(e.get('key') == 'tab-0' and e.get('label') == 'pegboard-finished.scadence'
               for e in opened)
    assert any((e.get('text') or '').startswith('Rendered ') for e in opened)

    missing = launch('examples/no-such-file.scadence')
    assert any('Open failed for examples/no-such-file.scadence' in (e.get('text') or '') for e in missing)
    assert not any(e.get('role') == 'tab' for e in launch())

    script = work / 'new.json'
    script.write_text('[{"t":0.05,"menu":"file-new"}]')
    assert any(e.get('role') == 'tab' for e in launch('--script', str(script), '--frames', '30'))

print('Positional open, missing path, default startup, and Rune scripting passed.')
