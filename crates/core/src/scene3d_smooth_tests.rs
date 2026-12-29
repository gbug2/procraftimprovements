//! What tells what a frame has changed of a canvas, for keeping up to date what is made from it.

use procraft_engine::geom::IRect;
use procraft_gpu::Gpu;

/// A canvas says where its picture was redrawn since a count of redraws, and that it can't for one
/// it never had.
#[test]
fn a_canvas_says_where_it_was_redrawn_since() {
    use procraft_engine::document::Document;
    use procraft_engine::geom::Vec2;
    use procraft_engine::stroke::Stamp;
    use procraft_gpu::{Canvas, StrokeStyle, StrokeTool};
    let Ok(gpu) = Gpu::headless() else { return eprintln!("skipped: no GPU") };
    let mut doc = Document::new(256, 256);
    let mut canvas = Canvas::new(&gpu, &doc).unwrap();
    canvas.render(&gpu, &mut doc, None);
    let count = canvas.composites();
    assert_eq!(canvas.composited_since(count), Some(Vec::new()));
    assert_eq!(canvas.composited_since(count + 1000), None);
    canvas.begin_stroke(doc.current(), StrokeStyle::new(StrokeTool::Paint, [1.0, 0.0, 0.0], 1.0));
    let mut dab = |x: f32| {
        canvas.add_stamps(&[Stamp::round(Vec2::new(x, 40.0), 6.0, 1.0)]);
        canvas.render(&gpu, &mut doc, None);
    };
    dab(30.0);
    dab(200.0);
    let parts = canvas.composited_since(count).unwrap();
    let holds = |x: i32| parts.iter().any(|p| !p.intersect(IRect::new(x, 40, x + 1, 41)).is_empty());
    assert!(holds(30) && holds(200), "{parts:?}");
    assert!(parts.iter().all(|p| p.y1 < 80), "{parts:?}");
}
