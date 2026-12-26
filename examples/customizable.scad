/* [Parameters] */
// Number of pegs on the base.
pegs = 3; // [1:1:6]
// Show the pegs above the base.
show_pegs = true;

/* [Advanced] */
// Height of each peg in millimeters.
peg_height = 10; // [2:0.5:24]

cube([70, 20, 4]);
if (show_pegs) {
    for (i = [0 : pegs - 1]) {
        translate([8 + i * 10, 10, 4]) cylinder(h = peg_height, r = 3, $fn = 16);
    }
}
