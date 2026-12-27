use praatrs_trials::mat::{self, Array, Class, Event, Limits, Struct, Value, Wanted};

fn read(bytes: &[u8]) -> praatrs_trials::Result<Vec<(String, Value)>> {
    let mut all = Vec::new();
    // Small limits, so that a hostile file cannot make the test slow.
    let limits = Limits {
        kept: 1 << 24,
        read: 1 << 26,
    };
    mat::read(bytes, limits, &|_| Wanted::Keep, &mut |event| {
        if let Event::Variable { name, value } = event {
            all.push((name, value));
        }
        Ok(())
    })?;
    Ok(all)
}

fn everything() -> Value {
    let numeric = |class, logical, dims: Vec<usize>, real: Vec<f64>| {
        Value::Numeric(Array {
            class,
            logical,
            dims,
            real,
            imaginary: None,
        })
    };
    let mut fields = vec![
        ("number".to_string(), Value::number(-1.5)),
        ("yes".to_string(), Value::logical(true)),
        ("text".to_string(), Value::text("h\u{e4}\u{1d11e} said")),
        ("no_text".to_string(), Value::text("")),
        ("nothing".to_string(), Value::empty()),
        (
            "names".to_string(),
            Value::cells(vec![
                Value::text("a"),
                Value::empty(),
                Value::row(vec![1.0, f64::NAN]),
            ]),
        ),
        (
            "a_name_that_is_longer_than_thirty_two".to_string(),
            Value::column(vec![1.0, 2.0, 3.0]),
        ),
        (
            "cube".to_string(),
            numeric(Class::Single, false, vec![2, 1, 3], vec![0.5; 6]),
        ),
        (
            "complex".to_string(),
            Value::Numeric(Array {
                class: Class::Double,
                logical: false,
                dims: vec![1, 2],
                real: vec![1.0, 2.0],
                imaginary: Some(vec![-1.0, 0.0]),
            }),
        ),
        (
            "array".to_string(),
            Value::Struct(Struct {
                dims: vec![1, 2],
                names: vec!["x".into(), "y".into()],
                values: vec![
                    Value::number(1.0),
                    Value::text("one"),
                    Value::number(2.0),
                    Value::text("two"),
                ],
            }),
        ),
    ];
    let integers = [
        (Class::Int8, -128.0),
        (Class::Uint8, 255.0),
        (Class::Int16, -32768.0),
        (Class::Uint16, 65535.0),
        (Class::Int32, -2147483648.0),
        (Class::Uint32, 4294967295.0),
        (Class::Int64, -9007199254740992.0),
        (Class::Uint64, 9007199254740992.0),
    ];
    for (class, extreme) in integers {
        fields.push((
            format!("{class:?}"),
            numeric(class, false, vec![3, 1], vec![0.0, 1.0, extreme]),
        ));
    }
    Value::structure(fields)
}

#[test]
fn what_is_written_is_read() {
    let value = everything();
    let file = mat::write(&[("s", &value), ("n", &Value::number(7.0))], "now");
    let all = read(&file).unwrap();
    // NaN is not equal to itself, so compare the printed form.
    assert_eq!(format!("{:?}", all[0]), format!("{:?}", ("s", &value)));
    assert_eq!(all[1], ("n".to_string(), Value::number(7.0)));
}

#[test]
fn elements_come_one_by_one_and_fields_can_be_left_out() {
    let mut value = everything();
    if let Value::Struct(s) = &mut value {
        let n = s.names.len();
        s.values.extend_from_within(..);
        s.dims = vec![1, 2];
        assert_eq!((s.len(), s.values.len()), (2, 2 * n));
    }
    let file = mat::write(&[("other", &Value::empty()), ("data", &value)], "");
    let wanted = |path: &[&str]| match path {
        ["data"] => Wanted::OneByOne,
        ["data", "text"] | ["data", "array"] | ["data", "array", "x"] => Wanted::Keep,
        _ => Wanted::Skip,
    };
    let mut seen = Vec::new();
    mat::read(&file[..], Limits::default(), &wanted, &mut |event| {
        let Event::Element {
            index,
            count,
            value,
            ..
        } = event
        else {
            panic!()
        };
        assert_eq!(count, 2);
        assert_eq!(value.get("number"), Some(&Value::Skipped));
        assert_eq!(value.at(&["array", "x"]), Some(&Value::number(1.0)));
        assert_eq!(value.at(&["array", "y"]), Some(&Value::Skipped));
        seen.push(index);
        Ok(())
    })
    .unwrap();
    assert_eq!(seen, [0, 1]);
}

#[test]
fn other_formats_are_named() {
    let mut hdf = b"MATLAB 7.3 MAT-file, Platform: PCWIN64".to_vec();
    hdf.resize(600, b' ');
    let says = |bytes: &[u8]| read(bytes).unwrap_err().to_string();
    assert!(says(&hdf).contains("-v7"));
    assert!(says(b"\x89HDF\r\n\x1a\n").contains("-v7"));
    assert!(says(b"# Created by Octave 9.4").contains("Octave"));
    assert!(says(b"").contains("not a MATLAB file"));
}

#[test]
fn damaged_files_give_errors_and_do_not_exhaust_memory() {
    let packed = mat::write(&[("s", &everything())], "");
    // Without compression, so that damage reaches the arrays.
    let mut plain = packed[..128].to_vec();
    let mut raw = Vec::new();
    std::io::Read::read_to_end(
        &mut flate2::read::ZlibDecoder::new(&packed[136..]),
        &mut raw,
    )
    .unwrap();
    plain.extend(raw);
    assert!(read(&plain).is_ok());
    for file in [&packed, &plain] {
        for n in 0..file.len() {
            let _ = read(&file[..n]);
        }
    }
    let mut state = 1u64;
    let mut random = |n: usize| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as usize % n
    };
    for _ in 0..30000 {
        let mut file = plain.clone();
        for _ in 0..1 + random(4) {
            let at = 128 + random(file.len() - 128);
            file[at] = [0, 1, 255, 127, random(256) as u8][random(5)];
        }
        let _ = read(&file);
    }
    // A header that announces 2^62 numbers, and a small file that expands to gigabytes.
    let zeros = Value::column(vec![0.0; 1 << 22]);
    let bomb = mat::write(&[("a", &zeros), ("b", &zeros)], "");
    assert!(bomb.len() < 1 << 17);
    assert!(read(&bomb)
        .unwrap_err()
        .to_string()
        .contains("too much data"));
}
