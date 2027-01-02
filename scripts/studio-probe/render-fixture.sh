#!/usr/bin/env bash
# Exercise the patched SolidCraft path tracer, not Scadence's modeling viewport.
set -euo pipefail

if [[ $# != 2 ]]; then
    echo 'Usage: bash scripts/studio-probe/render-fixture.sh <scadence> <patched-solidcraft-cli>' >&2
    exit 2
fi
scadence=$1
solidcraft=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$(mktemp -d "${TMPDIR:-/tmp}/scadence-studio-proof.XXXXXX")
printf 'Studio probe output: %s\n' "$out"

SCADENCE_SOLIDCRAFT_STRICT=1 "$scadence" export \
    "$root/crates/app/tests/fixtures/solidcraft/studio.scadence" --output "$out/fixture.sc"

jq -n '{commands: [
    {command:"appearance.assign", params:{bodies:["print"], color:[67,180,216], opacity:1}},
    {command:"appearance.assign", params:{bodies:["backdrop"], color:[231,178,48]}},
    {command:"render.settings.set", params:{name:"Studio", set:{
        background:[32,36,45], camera:{up:"z", target:[0,0,12], distance:72, fov:0.58, yaw:0, pitch:0.17, roll:0},
        job:{method:"gpu_path", options:{samples:64, max_depth:8, tone_map:"aces_fitted", lighting:{
            environment:[0.32,0.36,0.41],
            area_lights:[{center:[-25,-35,31],u:[-9,7,0],v:[7,9,10],radiance:[5,4.7,4.3]}]
        }}}
    }}}
]}' > "$out/opaque.json"

# Revision 4 follows opening this uncached fixture and the three edits above on v0.77.0.
# Colored Beer absorption makes the glass test tinted without changing the image alpha.
jq '.commands[0].params.opacity = 0.6 | .commands += [{command:"render.optics.bind", params:{
    name:"Studio", body_index:0, body_name:"print", expected_revision:4, optics:{
        ior:1.28, absorption_per_mm:[0.043,0.011,0.004], boundary:"closed_mesh", thickness_mm:0, shadow_transmission:false
    }
}}]' "$out/opaque.json" > "$out/transmissive.json"

for material in opaque transmissive; do
    "$solidcraft" run "$out/$material.json" --in "$out/fixture.sc" \
        --save "$out/$material.sc" --results --quiet > "$out/$material-recipe.log"
    jq -e 'type == "array"' "$out/$material-recipe.log" >/dev/null
    for width in 480 1920; do
        height=$((width * 9 / 16))
        for finish in plain printed; do
            if [[ $finish = printed ]]; then
                export SOLIDCRAFT_STUDIO_PRINT_PROBE=1
            else
                unset SOLIDCRAFT_STUDIO_PRINT_PROBE
            fi
            file="$out/$material-$width-$finish"
            "$solidcraft" render "$out/$material.sc" --setup Studio --width "$width" --height "$height" \
                --out "$file.png" --timeout 120 > "$file.log" 2>&1 || { tail -n 12 "$file.log" >&2; exit 1; }
        done
    done
done
