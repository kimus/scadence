include <dimensions.scad>

module base() {
    translate([-base_width / 2, -15, 0])
        cube([base_width, 30, base_height]);
}
