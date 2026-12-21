use super::*;
use crate::{
    fixtures::{self, Suite, fixture},
    model::Execution as Local,
};
use sha2::{Digest, Sha256};

fn input_of(case: &Fixture) -> Input {
    let FixtureInput::Images(input) = case.input else {
        panic!("images required")
    };
    input
}

fn assert_case(id: &str) {
    let case = fixture(id);
    validate_fixture(case).unwrap();
    let actual = run(input_of(case), Instant::now() + assembly::INVOCATION).unwrap();
    let (authored, differences) = evaluate(case, &actual).unwrap();
    assert_eq!(authored, actual.semantic, "{id}");
    assert_eq!(
        input_of(case).http.snapshot.content,
        actual.snapshot,
        "{id}"
    );
    assert!(differences.is_empty());
    assert!(!actual.snapshot.contains("PRIVATE"));
    assert!(storage(&authored, &actual).unwrap() > 0);
}
#[test]
fn ak10_base_redirect() {
    assert_case("images/base-redirect");
}
#[test]
fn ak10_corrupt() {
    assert_case("images/corrupt");
}
#[test]
fn ak10_fetch_failure() {
    assert_case("images/fetch-failure");
}
#[test]
fn ak10_jpeg_http_error() {
    assert_case("images/jpeg-http-error");
}
#[test]
fn ak10_media() {
    assert_case("images/media");
}
#[test]
fn ak10_responsive() {
    assert_case("images/responsive");
}
#[test]
fn ak10_simple_png() {
    assert_case("images/simple-png");
}
#[test]
fn ak10_unsupported() {
    assert_case("images/unsupported");
}

#[test]
fn ak10_catalogue_before_filter() {
    let cases = fixtures::select_suite(Some(Suite::Images), None).unwrap();
    assert_eq!(cases.len(), 8);
    let mut inventory = cases.iter().map(|f| **f).collect::<Vec<_>>();
    let mut bad = input_of(&inventory[0]);
    bad.http.snapshot.sha256 = "wrong";
    inventory[0].input = FixtureInput::Images(bad);
    assert!(fixtures::select_from(&inventory, None, Some("images/unsupported")).is_err());
    assert!(fixtures::select_from(&inventory[1..], Some(Suite::Images), None).is_err());
    inventory[0] = inventory[1];
    assert!(fixtures::select_from(&inventory, None, None).is_err());
    assert!(fixtures::select_suite(Some(Suite::Images), Some("assembly/inert-script")).is_err());
    assert!(fixtures::select_suite(None, Some("images/unknown")).is_err());
    let mut json = serde_json::to_value(expected(cases[1]).unwrap()).unwrap();
    json["owners"][0].as_object_mut().unwrap().remove("pixels");
    assert!(serde_json::from_value::<ExpectedImages>(json).is_err());
}

pub(crate) fn wrong_expectation() -> Fixture {
    let mut case = *fixture("images/base-redirect");
    let mut authored = expected(&case).unwrap();
    authored.owners[0].redirects[0].0 = 307;
    let content: &'static str =
        Box::leak(serde_json::to_string(&authored).unwrap().into_boxed_str());
    let FixtureKind::Runnable {
        checks: Checks::Independent(ref mut check),
    } = case.kind
    else {
        unreachable!()
    };
    let Expected::Images(ref mut data) = check.expected else {
        unreachable!()
    };
    data.content = content;
    data.sha256 = Box::leak(format!("{:x}", Sha256::digest(content)).into_boxed_str());
    case
}

#[test]
fn ak10_independent_mismatches_and_incomplete_rows() {
    let wrong = wrong_expectation();
    let case = fixture(wrong.id.0);
    let mut actual = run(input_of(case), Instant::now() + assembly::INVOCATION).unwrap();
    assert_eq!(evaluate(&wrong, &actual).unwrap().1, ["semantic"]);
    let original = actual.semantic.clone();
    for field in 0..10 {
        let row = &mut actual.semantic.owners[0];
        match field {
            0 => row.original = "/other.png".into(),
            1 => row.density = 2.,
            2 => row.presents = false,
            3 => row.decoder = "Jpeg".into(),
            4 => row.natural = None,
            5 => row.computed[0] = Some(9.),
            6 => row.layout[2] += 1.,
            7 => row.paint = "placeholder".into(),
            8 => row.selection = "ImgSrc[2] None".into(),
            _ => row.clip[2] = 2.,
        }
        assert_eq!(evaluate(case, &actual).unwrap().1, ["semantic"]);
        actual.semantic = original.clone();
    }
    actual.snapshot.push('!');
    assert_eq!(evaluate(case, &actual).unwrap().1, ["debug_snapshot"]);
    actual.semantic.owners[0].layout[1] = f32::NAN;
    assert!(evaluate(case, &actual).is_err());
    actual.semantic.owners.clear();
    assert!(evaluate(case, &actual).is_err());
    let media = fixture("images/media");
    let mut actual = run(input_of(media), Instant::now() + assembly::INVOCATION).unwrap();
    actual.semantic.media[1] = actual.semantic.media[1].replace("shadowed=true", "shadowed=false");
    assert_eq!(evaluate(media, &actual).unwrap().1, ["semantic"]);
}

#[test]
fn ak10_deadline_and_retirement_stop_publication() {
    let selected = fixtures::select_suite(Some(Suite::Images), None).unwrap();
    assert!(run(input_of(selected[0]), Instant::now()).is_err());
    let mut starts = 0;
    let mut out = Vec::new();
    let mut diagnostics = Vec::new();
    let code = crate::publish_local(
        &selected,
        Some(Suite::Images),
        |_| {
            starts += 1;
            assembly::tests::unresolved()
        },
        &mut out,
        &mut diagnostics,
    )
    .unwrap();
    assert_eq!((code, starts), (2, 1));
    assert!(out.is_empty());
    assert!(
        String::from_utf8(diagnostics)
            .unwrap()
            .contains("case_results=not_published")
    );
    let result =
        crate::report::evaluate(&wrong_expectation(), Local::Error(invalid("incomplete"))).status();
    assert_eq!(result, "ERROR");
}

#[test]
fn ak10_rejects_missing_paint_and_incomplete_debug_evidence() {
    use observe::paint_outcome;
    let draw = "image[0] owner=Some(0) box Drawn alt=Absent raster=Some([3, 1])";
    assert!(paint_outcome(draw, false, true, Some([3, 1]), (0, 0, 0, 0)).is_err());
    assert!(paint_outcome(draw, false, true, Some([1, 1]), (1, 0, 0, 0)).is_err());
    assert!(paint_outcome(" box Failed(Network) ", false, true, None, (0, 1, 0, 2)).is_err());
    assert!(
        paint_outcome(
            " transparent Failed(Unsupported) ",
            true,
            true,
            None,
            (0, 1, 1, 0)
        )
        .is_err()
    );
    // Use real producers to demonstrate that a valid footer cannot
    // conceal a removed or incorrectly indexed row.
    for (id, declarations, media) in [
        (
            "images/responsive",
            vec![
                (true, 0),
                (true, 3),
                (false, 1),
                (false, 1),
                (false, 1),
                (false, 1),
                (true, 0),
            ],
            0,
        ),
        ("images/media", vec![], 10),
    ] {
        let input = input_of(fixture(id));
        let actual = run(input, Instant::now() + assembly::INVOCATION).unwrap();
        let d = &actual.diagnostics;
        let snapshots = d.browser_snapshots();
        let check = |rows: &[String; 6]| {
            observe::complete(
                rows,
                declarations.iter().copied(),
                input.targets.len(),
                media,
                false,
            )
        };
        check(&snapshots).unwrap();
        for (i, prefix) in ["  img[", "  img[", "owner=", "owner=", "owner=", "media["]
            .iter()
            .enumerate()
        {
            if i < 2 && declarations.is_empty() || i == 5 && media == 0 {
                continue;
            }
            let row = snapshots[i]
                .lines()
                .find(|line| line.starts_with(*prefix))
                .unwrap();
            let mut bad = snapshots.clone();
            bad[i] = snapshots[i].replacen(&format!("{row}\n"), "", 1);
            assert!(check(&bad).is_err());
            bad[i] = snapshots[i].replacen(row, &row.replacen('0', "9", 1), 1);
            assert!(check(&bad).is_err());
        }
        let missing = d.sizing.lines().find(|l| l.starts_with("image[")).unwrap();
        let bad = d.sizing.replacen(&format!("{missing}\n"), "", 1);
        assert!(observe::sizing_rows(&bad, input.targets.len()).is_err());
        if media == 0 {
            for i in [0, 1] {
                let mut bad = snapshots.clone();
                bad[i] = bad[i].replacen("candidate[1]", "candidate[2]", 1);
                assert!(check(&bad).is_err());
            }
        }
    }
}

#[test]
fn ak10_indexed_coverage_and_undecorated_poster() {
    use egui::{Color32, Mesh, Rect, Shape, epaint::ClippedShape, pos2};
    let rect = Rect::from_min_max(pos2(0., 100.), pos2(100., 200.));
    let mut mesh = Mesh::default();
    mesh.add_rect_with_uv(
        rect,
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color32::WHITE,
    );
    assert!(observe::covers_rectangle(&mesh, rect));
    mesh.indices.copy_within(..3, 3);
    assert!(mesh.is_valid() && !observe::covers_rectangle(&mesh, rect));
    mesh.indices.fill(0);
    assert!(mesh.is_valid() && !observe::covers_rectangle(&mesh, rect));
    let mut shapes = vec![ClippedShape {
        clip_rect: Rect::EVERYTHING,
        shape: Shape::rect_filled(
            Rect::from_min_max(pos2(0., 0.), pos2(640., 480.)),
            0.,
            Color32::WHITE,
        ),
    }];
    assert!(observe::transparent_poster(&shapes, rect));
    shapes.push(ClippedShape {
        clip_rect: rect,
        shape: Shape::rect_filled(rect, 0., Color32::BLACK),
    });
    assert!(!observe::transparent_poster(&shapes, rect));
    shapes[1].clip_rect = Rect::EVERYTHING;
    assert!(!observe::transparent_poster(&shapes, rect));
    shapes[1].clip_rect = Rect::NOTHING;
    assert!(observe::transparent_poster(&shapes, rect));
}
