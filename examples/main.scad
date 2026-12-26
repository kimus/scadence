include <lib/base.scad>
use <lib/peg.scad>

base();
for (x = [-18, 18]) {
    translate([x, 0, base_height]) peg();
}
