use super::*;

#[derive(Debug)]
pub struct PatternAxis {
    pub count: Range<usize>,
    pub distance: Range<usize>,
    pub total: bool,
}

pub(super) fn read_pattern(
    model: &mut Model,
    name: &str,
    rhs: Tokens<'_>,
    variables: &BTreeSet<&str>,
    declaration: Range<usize>,
) -> Result<(), String> {
    let args = rhs.slice(1..rhs.len()).list("(", ")")?;
    let [seed, options] = args.as_slice() else {
        return Err("Expected pattern(body, { type: \"linear\", ... })".into());
    };
    let seed = seed
        .ident(0)
        .filter(|_| seed.len() == 1)
        .ok_or("Pattern needs one solid seed")?;
    if !model
        .by_binding(seed)
        .is_some_and(|feature| model.is_current(feature))
    {
        return Err(format!("Pattern seed {seed} is not a current solid body"));
    }
    let options = options.options()?;
    if !options
        .get("type")
        .is_some_and(|t| t.text() == "\"linear\"")
    {
        return Err("Only linear patterns are supported".into());
    }
    if options
        .keys()
        .any(|key| !matches!(*key, "type" | "x" | "y" | "z"))
    {
        return Err("Unknown linear pattern property".into());
    }
    let mut axes = [None, None, None];
    for (axis, key) in axes.iter_mut().zip(["x", "y", "z"]) {
        let Some(arg) = options.get(key) else {
            continue;
        };
        let opts = arg.options()?;
        let count = opts.get("count").ok_or("Pattern axis needs count")?;
        let (distance, total) = match (opts.get("spacing"), opts.get("distance"), opts.len()) {
            (Some(spacing), None, 2) => (spacing, false),
            (None, Some(distance), 2) => (distance, true),
            _ => return Err("Pattern axis needs either spacing or distance, not both".into()),
        };
        count.validate(variables)?;
        distance.validate(variables)?;
        *axis = Some(PatternAxis {
            count: count.span(),
            distance: distance.span(),
            total,
        });
    }
    if axes.iter().all(Option::is_none) {
        return Err("Linear pattern needs at least one axis".into());
    }
    model.consumed.insert(seed.into());
    model.features.push(Feature {
        body: Item {
            id: name.into(),
            name: format!("Pattern {}", model.features.len() + 1),
            hidden: false,
        },
        binding: name.into(),
        declaration,
        geometry: Geometry::Pattern {
            seed: seed.into(),
            axes: Box::new(axes),
        },
    });
    Ok(())
}

impl PatternAxis {
    pub(super) fn reach(&self, source: &str) -> String {
        let d = &source[self.distance.clone()];
        if self.total {
            format!("abs({d})")
        } else {
            format!("abs(({d})*({}-1))", &source[self.count.clone()])
        }
    }
}

pub(super) fn emit_pattern(source: &str, seed: &str, axes: &[Option<PatternAxis>; 3]) -> String {
    use std::fmt::Write as _;
    let mut declarations = String::new();
    let mut assertions = String::new();
    for (i, axis) in axes.iter().enumerate() {
        let (count, distance, total) = axis.as_ref().map_or(("1", "0", false), |axis| {
            (
                &source[axis.count.clone()],
                &source[axis.distance.clone()],
                axis.total,
            )
        });
        let step = if total {
            format!("$pd{i}/($pn{i}-1)")
        } else {
            format!("$pd{i}")
        };
        write!(
            declarations,
            "$pn{i}={count}; $pd{i}={distance}; $ps{i}=$pn{i}==1?0:{step}; "
        )
        .unwrap();
        write!(assertions, "assert($pn{i}>=1 && floor($pn{i})==$pn{i}, \"Pattern count must be a positive integer\") assert($pn{i}==1 || $pd{i}!=0, \"Pattern spacing or distance must be nonzero when repeating\") ").unwrap();
    }
    // Validate the full count before entering any loop, including nested patterns.
    format!(
        "{declarations} $pc=$pn0*$pn1*$pn2; $pb=is_undef($scadence_pattern_budget)?4096:$scadence_pattern_budget; {assertions} assert($pc<=$pb, \"Pattern exceeds the 4096 instance limit\") let($scadence_pattern_budget=$pb/$pc) union() for(i=[0:$pn0-1],j=[0:$pn1-1],k=[0:$pn2-1]) translate([i*$ps0,j*$ps1,k*$ps2]) scadence_body_{seed}();"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: &str = "// scadence-model:1\nconst seed=box({size:[1,1,1]});\n";

    #[test]
    fn spacing_matches_total_distance_and_seed_is_consumed() {
        let source = format!(
            "{SEED}const copies=pattern(seed,{{type:\"linear\",x:{{count:5,spacing:40}},y:{{count:1,distance:0}},z:{{count:2,spacing:-5}}}});\n"
        );
        let model = read(&source).unwrap();
        assert_eq!(
            model
                .bodies()
                .map(|f| f.body.id.as_str())
                .collect::<Vec<_>>(),
            ["copies"]
        );
        assert!(model.is_referenced("seed"));
        let total = source.replace("spacing:40", "distance:160");
        let a = crate::render_model(&source, None).result.unwrap();
        let b = crate::render_model(&total, None).result.unwrap();
        assert_eq!(a.mesh.positions, b.mesh.positions);
        assert_eq!(a.mesh.triangle_count(), 120);
        assert!(a.mesh.positions.contains(&[161., 1., -4.]));
    }

    #[test]
    fn rejects_bad_options_and_bounds_expansion() {
        assert!(read(&format!("{SEED}const copies=pattern(seed,{{type:\"linear\",x:{{count:5,spacing:4,distance:12}}}});\n")).is_err());
        for (count, error) in [
            ("2.5", "positive integer"),
            ("0", "positive integer"),
            ("4097", "instance limit"),
        ] {
            let source = format!(
                "{SEED}const copies=pattern(seed,{{type:\"linear\",x:{{count:{count},spacing:4}}}});\n"
            );
            assert!(
                crate::render_model(&source, None)
                    .result
                    .unwrap_err()
                    .contains(error)
            );
        }
        let nested = format!(
            "{SEED}const copies=pattern(seed,{{type:\"linear\",x:{{count:100,spacing:4}}}});\nconst grid=pattern(copies,{{type:\"linear\",y:{{count:100,spacing:4}}}});\n"
        );
        assert!(
            crate::render_model(&nested, None)
                .result
                .unwrap_err()
                .contains("instance limit")
        );
    }
}
