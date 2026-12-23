use super::{Input, Result, invalid};
use crate::{assembly::execute::owned_url, networking::bounds::Buffer};
use browser::tab::{CompletedPageFrame, CssReferenceOutcome, ObservedImage};
use css::values::{Length, LengthPercentage};
use egui::{Color32, Rect, Shape, TextureId};
use html::{Node, internal::Id};
use serde::{Deserialize, Serialize};
use std::{io::Write, net::SocketAddrV4};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Facts {
    pub version: u8,
    pub document: String,
    pub base: String,
    pub css_urls: Vec<String>,
    pub pending: Vec<f32>,
    pub sources: Vec<String>,
    pub owners: Vec<Owner>,
    pub media: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Owner {
    pub target: String,
    pub selection: String,
    pub density: f64,
    pub presents: bool,
    pub operation: usize,
    pub visible: bool,
    pub original: String,
    pub redirects: Vec<(u16, String)>,
    pub response: String,
    pub status: u16,
    pub http_error: bool,
    pub mime: String,
    pub delivered: usize,
    pub retained: usize,
    pub transport: String,
    pub attempts: u8,
    pub signature: String,
    pub decoder: String,
    pub result: String,
    #[serde(deserialize_with = "nullable")]
    pub pixels: Option<[u32; 2]>,
    #[serde(deserialize_with = "nullable")]
    pub natural: Option<[f64; 2]>,
    pub hints: String,
    pub alt: String,
    pub hint_axes: [bool; 2],
    pub computed: [Option<f32>; 2],
    pub layout: [f32; 4],
    pub paint: String,
    pub destination: [f32; 4],
    pub clip: [f32; 4],
}

fn nullable<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

impl Facts {
    pub(super) fn validate(&self, input: Input) -> Result<()> {
        if self.version != 1
            || !self
                .owners
                .iter()
                .map(|o| o.target.as_str())
                .eq(input.targets.iter().copied())
            || self.media.len() > 16
            || self.sources.len() > 16
            || self.css_urls.len() > 4
            || self.pending.len() != if input.gate { 2 } else { 0 }
            || !super::http::wire_path(&self.document)
            || !super::http::wire_path(self.base.strip_suffix('/').unwrap_or(&self.base))
            || self.css_urls.iter().any(|url| !super::http::wire_path(url))
            || self.pending.iter().any(|v| !v.is_finite() || *v <= 0.)
            || self
                .media
                .iter()
                .chain(&self.sources)
                .any(|s| s.is_empty() || s.len() > 256 || s.contains([':', '\n', '@']))
        {
            return Err(invalid("incomplete image inventory"));
        }
        for (i, o) in self.owners.iter().enumerate() {
            if o.operation > i
                || !o.density.is_finite()
                || o.density <= 0.
                || o.redirects.len() > 1
                || !super::http::wire_path(&o.original)
                || !super::http::location(&o.response)
                || !o.response.starts_with('/')
                || o.redirects.iter().any(|(status, path)| {
                    !matches!(status, 302 | 307)
                        || !path.starts_with('/')
                        || !super::http::location(path)
                })
                || !matches!(o.status, 200 | 404)
                || o.computed.iter().flatten().any(|v| !v.is_finite())
                || o.natural
                    .is_some_and(|size| size.iter().any(|v| !v.is_finite() || *v <= 0.))
                || o.delivered == 0
                || o.delivered > super::http::BODY
                || o.retained > o.delivered
                || o.attempts > 1
                || o.layout
                    .iter()
                    .chain(&o.destination)
                    .chain(&o.clip)
                    .any(|x| !x.is_finite())
                || o.layout[2..]
                    .iter()
                    .chain(&o.destination[2..])
                    .chain(&o.clip[2..])
                    .any(|x| *x <= 0.)
                || [
                    &o.paint,
                    &o.result,
                    &o.mime,
                    &o.selection,
                    &o.alt,
                    &o.hints,
                    &o.transport,
                    &o.decoder,
                    &o.signature,
                ]
                .iter()
                .any(|s| s.is_empty() || s.len() > 128 || s.contains([':', '@', '\n']))
            {
                return Err(invalid("incomplete image owner"));
            }
        }
        Ok(())
    }

    // Pin each complete producer trace as well as the normalized cross-stage facts.
    pub(super) fn snapshot(&self, diagnostics: &Diagnostics) -> Result<String> {
        let mut out = Buffer::new(super::input::SNAPSHOT);
        self.write_snapshot(&mut out, diagnostics)
            .map_err(|_| invalid("image golden bound"))?;
        String::from_utf8(out.finish()).map_err(|_| invalid("image snapshot encoding"))
    }
    fn write_snapshot(&self, out: &mut Buffer, diagnostics: &Diagnostics) -> std::io::Result<()> {
        writeln!(
            out,
            "images v1\n## discovery\n{} base={} css={:?}",
            self.document, self.base, self.css_urls
        )?;
        out.write_all(diagnostics.discovery.as_bytes())?;
        for (i, o) in self.owners.iter().enumerate() {
            writeln!(out, "{i} {} alt={}", o.target, o.alt)?;
        }
        writeln!(out, "## selection\nsources={:?}", self.sources)?;
        out.write_all(diagnostics.selection.as_bytes())?;
        for o in &self.owners {
            writeln!(
                out,
                "{} {}x presents={} operation={} visible={}",
                o.selection, o.density, o.presents, o.operation, o.visible
            )?;
        }
        writeln!(out, "## fetch")?;
        out.write_all(diagnostics.acquisition.as_bytes())?;
        for o in &self.owners {
            writeln!(
                out,
                "{} {:?} -> {} {} {} {}/{} {}",
                o.original,
                o.redirects,
                o.response,
                o.status,
                o.mime,
                o.retained,
                o.delivered,
                o.transport
            )?;
        }
        writeln!(out, "## decoder")?;
        for o in &self.owners {
            writeln!(
                out,
                "{} -> {} attempts={}",
                o.signature, o.decoder, o.attempts
            )?;
        }
        writeln!(out, "## decode")?;
        out.write_all(diagnostics.decoding.as_bytes())?;
        for o in &self.owners {
            writeln!(out, "{} {:?}", o.result, o.pixels)?;
        }
        writeln!(out, "## intrinsic")?;
        out.write_all(diagnostics.intrinsic.as_bytes())?;
        for o in &self.owners {
            writeln!(out, "{} natural={:?}", o.hints, o.natural)?;
        }
        writeln!(out, "## layout\npending={:?}", self.pending)?;
        out.write_all(diagnostics.pending_sizing.as_bytes())?;
        out.write_all(diagnostics.sizing.as_bytes())?;
        for o in &self.owners {
            writeln!(
                out,
                "{:?} hints={:?} -> {:?}",
                o.computed, o.hint_axes, o.layout
            )?;
        }
        writeln!(out, "## paint")?;
        out.write_all(diagnostics.paint.as_bytes())?;
        for o in &self.owners {
            writeln!(out, "{} {:?} clip={:?}", o.paint, o.destination, o.clip)?;
        }
        writeln!(out, "## media\nrecords={}", self.media.len())?;
        out.write_all(diagnostics.media.as_bytes())?;
        for row in &self.media {
            writeln!(out, "{row}")?;
        }
        let posters: Vec<_> = self
            .owners
            .iter()
            .filter(|o| o.selection.starts_with("VideoPoster"))
            .collect();
        writeln!(out, "## posters\nattachments={}", posters.len())?;
        for o in posters {
            writeln!(out, "{} {} {}", o.target, o.result, o.paint)?;
        }
        Ok(())
    }
}

fn path(url: &addressing::BrowserUrl, listener: SocketAddrV4) -> Result<String> {
    if !owned_url(url, listener)
        || url.query().is_some()
        || url.path().len() > 128
        || url.fragment().is_some_and(|s| !super::http::fragment(s))
    {
        return Err(invalid("foreign image URL"));
    }
    let mut result = url.path().to_owned();
    if let Some(fragment) = url.fragment() {
        result.push('#');
        result.push_str(fragment);
    }
    Ok(result)
}

fn target(node: &Node, name: &str) -> Result<Id> {
    let mut found = None;
    let mut stack = vec![node];
    let mut budget = 256usize;
    while let Some(node) = stack.pop() {
        budget = budget
            .checked_sub(1)
            .ok_or_else(|| invalid("image DOM limit"))?;
        if let Node::Element { element } = node
            && element
                .attributes()
                .iter()
                .any(|a| a.local_name() == "id" && a.value() == name)
            && found.replace(element.id()).is_some()
        {
            return Err(invalid("duplicate image target"));
        }
        if let Some(children) = node.children() {
            stack.extend(children);
        }
    }
    found.ok_or_else(|| invalid("missing image target"))
}

fn geometry(frame: &CompletedPageFrame<'_>, id: Id) -> Result<Option<[f32; 4]>> {
    let mut stack = vec![frame.layout().root()];
    let mut found = None;
    let mut budget = 256usize;
    while let Some(node) = stack.pop() {
        budget = budget
            .checked_sub(1)
            .ok_or_else(|| invalid("image layout limit"))?;
        if node.direct_node_id() == Some(id) {
            let r = node.rect();
            let rect = [r.x, r.y, r.width, r.height];
            if rect.iter().any(|n| !n.is_finite()) || found.replace(rect).is_some() {
                return Err(invalid("ambiguous image geometry"));
            }
        }
        stack.extend(node.children());
    }
    Ok(found)
}

fn sizing(frame: &CompletedPageFrame<'_>, count: usize) -> Result<String> {
    let assembly = frame.assembly().map_err(|_| invalid("assembly missing"))?;
    let styles =
        css::build_style_tree_from_computed_styles(frame.document(), assembly.computed_style())
            .map_err(|_| invalid("computed style mismatch"))?;
    let layout = frame
        .layout()
        .materialize(&styles)
        .map_err(|_| invalid("retained layout missing"))?;
    let snapshot = layout.to_image_sizing_debug_snapshot();
    sizing_rows(&snapshot, count)?;
    Ok(snapshot)
}

pub(super) fn pending(frame: &CompletedPageFrame<'_>, input: Input) -> Result<(Vec<f32>, String)> {
    let id = target(frame.document(), "override")?;
    let rect = geometry(frame, id)?.ok_or_else(|| invalid("pending layout"))?;
    let snapshot = sizing(frame, input.targets.len())?;
    if !snapshot.contains("Pending") {
        return Err(invalid("pending sizing evidence"));
    }
    Ok((rect[2..].to_vec(), snapshot))
}

#[derive(Default)]
pub(super) struct Uploads(Vec<(TextureId, [usize; 2], Vec<Color32>)>);
impl Uploads {
    pub(super) fn collect(&mut self, output: &egui::FullOutput) -> Result<()> {
        for (id, delta) in &output.textures_delta.set {
            if *id == TextureId::default() {
                continue;
            }
            let egui::ImageData::Color(image) = &delta.image;
            if self.0.len() >= 2
                || self.0.iter().any(|u| u.0 == *id)
                || image.pixels.len() > 32
                || delta.pos.is_some()
                || delta.options != egui::TextureOptions::LINEAR
            {
                return Err(invalid("invalid image upload"));
            }
            self.0.push((*id, image.size, image.pixels.clone()));
        }
        if self
            .0
            .iter()
            .any(|u| output.textures_delta.free.contains(&u.0))
        {
            return Err(invalid("retired image texture"));
        }
        Ok(())
    }
    fn verify(&self, id: TextureId, row: &ObservedImage<'_>) -> Result<()> {
        let (_, size, pixels) = self
            .0
            .iter()
            .find(|u| u.0 == id)
            .ok_or_else(|| invalid("missing current upload"))?;
        if row.ratio != Some(size.map(|v| v as u32)) {
            return Err(invalid("upload dimensions"));
        }
        if row.decoder.selected.as_deref() == Some("Png") {
            let expected = [
                Color32::from_rgb(215, 30, 40),
                Color32::from_rgba_unmultiplied(0, 100, 240, 128),
                Color32::from_rgb(30, 200, 40),
            ];
            if expected.get(..size[0]) != Some(pixels.as_slice()) {
                return Err(invalid("PNG color or alpha mismatch"));
            }
        }
        Ok(())
    }
}

fn trace_rect(line: &str, key: &str) -> Result<Rect> {
    let text = line
        .split_once(key)
        .and_then(|(_, s)| s.split_whitespace().next())
        .ok_or_else(|| invalid("missing paint geometry"))?;
    let [x, y, right, bottom]: [f32; 4] =
        serde_json::from_str(text).map_err(|_| invalid("invalid paint geometry"))?;
    let rect = Rect::from_min_max(egui::pos2(x, y), egui::pos2(right, bottom));
    if !rect.is_finite() || !rect.is_positive() {
        return Err(invalid("empty paint geometry"));
    }
    Ok(rect)
}

// Two triangles cover a rectangle exactly when each uses three distinct
// corners and their shared edge is a diagonal. Winding is immaterial.
pub(super) fn covers_rectangle(mesh: &egui::Mesh, dest: Rect) -> bool {
    if !dest.is_finite()
        || !dest.is_positive()
        || mesh.vertices.len() != 4
        || mesh.indices.len() != 6
        || !mesh.is_valid()
        || mesh.calc_bounds() != dest
    {
        return false;
    }
    let corners = [
        dest.left_top(),
        dest.right_top(),
        dest.right_bottom(),
        dest.left_bottom(),
    ];
    let uvs = [
        egui::pos2(0., 0.),
        egui::pos2(1., 0.),
        egui::pos2(1., 1.),
        egui::pos2(0., 1.),
    ];
    let mut triangles = [0u8; 2];
    for (i, &index) in mesh.indices.iter().enumerate() {
        let v = mesh.vertices[index as usize];
        let Some(corner) = corners.iter().position(|&p| p == v.pos) else {
            return false;
        };
        if v.uv != uvs[corner] || v.color != Color32::WHITE {
            return false;
        }
        triangles[i / 3] |= 1 << corner;
    }
    triangles.iter().all(|t| t.count_ones() == 3)
        && matches!(triangles[0] & triangles[1], 0b0101 | 0b1010)
}

// The failed video fixture has no decoration and no overlapping siblings.
// The page background behind it and shapes clipped away are independent.
pub(super) fn transparent_poster(shapes: &[egui::epaint::ClippedShape], content: Rect) -> bool {
    let viewport = Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(
            crate::environment::WIDTH as f32,
            crate::environment::HEIGHT as f32,
        ),
    );
    let mut background = true;
    for shape in shapes {
        let visible = shape
            .shape
            .visual_bounding_rect()
            .intersect(shape.clip_rect);
        if !visible.intersect(content).is_positive() {
            continue;
        }
        match &shape.shape {
            Shape::Noop => {}
            Shape::Rect(r)
                if r.fill == Color32::TRANSPARENT && r.stroke.is_empty() && r.brush.is_none() => {}
            Shape::Rect(r)
                if background
                    && r.fill == Color32::WHITE
                    && r.brush.is_none()
                    && r.stroke.is_empty()
                    && r.rect.contains_rect(viewport)
                    && shape.clip_rect.contains_rect(viewport) =>
            {
                background = false
            }
            _ => return false,
        }
    }
    true
}

fn painted(
    frame: &CompletedPageFrame<'_>,
    row: &ObservedImage<'_>,
    uploads: &Uploads,
    line: &str,
    index: usize,
    layout: [f32; 4],
) -> Result<(String, [f32; 4], [f32; 4])> {
    let poster = row.source == "VideoPoster";
    let role = if poster { "poster" } else { "image" };
    if !line.starts_with(&format!("{role}[{index}] owner=Some({index}) box ")) {
        return Err(invalid("paint owner mismatch"));
    }
    let dest = trace_rect(line, "destination=")?;
    let clip = trace_rect(line, "clip=")?;
    let assembly = frame.assembly().map_err(|_| invalid("paint assembly"))?;
    let mut nodes = vec![assembly.paint().tree().root()];
    let mut anchor = None;
    let mut budget = 256usize;
    while let Some(node) = nodes.pop() {
        budget = budget
            .checked_sub(1)
            .ok_or_else(|| invalid("paint traversal budget"))?;
        for primitive in node.primitives() {
            if let gfx::paint::PaintPrimitive::Replaced(item) = primitive
                && item.source.is_some_and(|s| s.node_id == row.owner)
                && anchor.replace(item.rect).is_some()
            {
                return Err(invalid("ambiguous paint anchor"));
            }
        }
        nodes.extend(node.children());
    }
    let anchor = anchor.ok_or_else(|| invalid("missing paint anchor"))?;
    if [anchor.width, anchor.height] != layout[2..] || !dest.contains_rect(clip) {
        return Err(invalid("paint and layout disagree"));
    }
    if poster && row.ratio.is_none() && !transparent_poster(&frame.output().shapes, clip) {
        return Err(invalid("unexpected content over failed poster"));
    }
    let mut meshes = 0;
    let mut fill = 0;
    let mut border = 0;
    let mut cross = 0;
    for shape in &frame.output().shapes {
        if shape.clip_rect != clip {
            continue;
        }
        match &shape.shape {
            Shape::Mesh(mesh) if mesh.texture_id != TextureId::default() => {
                meshes += 1;
                if Some(mesh.texture_id) != row.decoder.texture
                    || !row.presents
                    || !covers_rectangle(mesh, dest)
                {
                    return Err(invalid("incorrect indexed image mesh"));
                }
                uploads.verify(mesh.texture_id, row)?;
            }
            Shape::Rect(r) if r.rect == dest => {
                fill += usize::from(r.fill == Color32::from_gray(220));
                border +=
                    usize::from(r.stroke.color == Color32::from_gray(120) && r.stroke.width == 1.);
            }
            Shape::LineSegment { stroke, .. }
                if stroke.color == Color32::from_rgba_unmultiplied(220, 80, 80, 140) =>
            {
                cross += 1
            }
            _ => {}
        }
    }
    let outcome = paint_outcome(
        line,
        poster,
        row.presents,
        row.ratio,
        (meshes, fill, border, cross),
    )?;
    Ok((
        outcome.into(),
        [
            dest.left() - anchor.x,
            dest.top() - anchor.y,
            dest.width(),
            dest.height(),
        ],
        [
            clip.left() - anchor.x,
            clip.top() - anchor.y,
            clip.width(),
            clip.height(),
        ],
    ))
}

fn computed(value: Option<LengthPercentage>) -> Result<Option<f32>> {
    match value {
        None => Ok(None),
        Some(LengthPercentage::Length(Length::Px(v))) if v.is_finite() => Ok(Some(v)),
        _ => Err(invalid("unexpected computed dimension")),
    }
}

fn require_line(lines: &mut std::str::Lines<'_>, expected: &str) -> Result<()> {
    if lines.next() != Some(expected) {
        return Err(invalid("missing or inconsistent image diagnostic"));
    }
    Ok(())
}
fn require_row(lines: &mut std::str::Lines<'_>, prefix: &str) -> Result<()> {
    if !lines
        .next()
        .is_some_and(|s| s.starts_with(prefix) && s.len() > prefix.len())
    {
        return Err(invalid("missing or misordered image row"));
    }
    Ok(())
}
fn finish_rows(mut lines: std::str::Lines<'_>, footer: &str) -> Result<()> {
    require_line(&mut lines, footer)?;
    if lines.next().is_some() {
        return Err(invalid("trailing image diagnostics"));
    }
    Ok(())
}
pub(super) fn sizing_rows(snapshot: &str, count: usize) -> Result<()> {
    let mut lines = snapshot.lines();
    require_line(&mut lines, "version: 1")?;
    require_line(&mut lines, "image-sizing")?;
    for i in 0..count {
        require_row(&mut lines, &format!("image[{i}] mode="))?;
    }
    finish_rows(lines, &format!("images={count} omitted=0 limit=none"))
}

// These authored documents have clean URL and srcset syntax, including
// the deferred width descriptor. A new diagnostic needs explicit review.
pub(super) fn complete(
    snapshots: &[String; 6],
    declarations: impl Iterator<Item = (bool, usize)>,
    owners: usize,
    media: usize,
    frozen: bool,
) -> Result<()> {
    if snapshots
        .iter()
        .any(|s| s.len() > 16 * 1024 || !s.ends_with('\n'))
    {
        return Err(invalid("invalid Browser image snapshot extent"));
    }
    let mut discovery = snapshots[0].lines();
    let mut selection = snapshots[1].lines();
    require_line(&mut discovery, "ImageDiscovery {")?;
    require_line(&mut selection, "ImageSelection v1 {")?;
    let mut ordinary = 0;
    let mut rows = 0;
    for (index, (is_owner, entries)) in declarations.enumerate() {
        let role = if is_owner { "img" } else { "source" };
        ordinary += usize::from(is_owner);
        rows += 1 + entries;
        let prefix = format!("  {role}[{index}] picture=");
        for lines in [&mut discovery, &mut selection] {
            require_row(lines, &prefix)?;
            for candidate in 0..entries {
                require_row(
                    lines,
                    &format!("    occurrence[{index}] candidate[{candidate}] "),
                )?;
            }
        }
    }
    for lines in [&mut discovery, &mut selection] {
        require_line(
            lines,
            "  availability=committed semantic-complete=true formatting-complete=true",
        )?;
    }
    require_line(
        &mut discovery,
        &format!("  rows={rows}/{rows} diagnostics=0/0 syntax-total=0 ah-total=0"),
    )?;
    require_line(
        &mut discovery,
        "  structural-omission=None diagnostic-limit=false",
    )?;
    finish_rows(discovery, "}")?;
    let base = if frozen { "frozen" } else { "fallback" };
    require_row(
        &mut selection,
        &format!("  base={base} owners={ordinary} unissued-jobs={ordinary} sources-evaluated="),
    )?;
    require_line(
        &mut selection,
        &format!(
            "  rows={rows}/{rows} diagnostics=0/0 structural-omission=None diagnostic-omission=false"
        ),
    )?;
    finish_rows(selection, "}")?;
    for snapshot in &snapshots[2..5] {
        let mut lines = snapshot.lines();
        for i in 0..owners {
            require_row(&mut lines, &format!("owner={i} "))?;
        }
        finish_rows(lines, &format!("owners={owners} omitted=0 reason=None"))?;
    }
    let mut lines = snapshots[5].lines();
    for i in 0..media {
        require_row(&mut lines, &format!("media[{i}] "))?;
    }
    finish_rows(
        lines,
        &format!(
            "media={media} omitted=0 diagnostics-omitted=0 reason=None inventory-refusal=None deferred-refusal=None"
        ),
    )
}

#[derive(Debug, Serialize, PartialEq)]
pub(super) struct Diagnostics {
    layout_viewport_width: f32,
    output_scale: f32,
    discovery: String,
    selection: String,
    acquisition: String,
    decoding: String,
    intrinsic: String,
    media: String,
    pending_sizing: String,
    pub(super) sizing: String,
    paint: String,
}

#[cfg(test)]
impl Diagnostics {
    pub(super) fn browser_snapshots(&self) -> [String; 6] {
        [
            self.discovery.clone(),
            self.selection.clone(),
            self.acquisition.clone(),
            self.decoding.clone(),
            self.intrinsic.clone(),
            self.media.clone(),
        ]
    }
}

pub(super) fn read(
    frame: &CompletedPageFrame<'_>,
    input: Input,
    listener: SocketAddrV4,
    uploads: &Uploads,
    pending: &(Vec<f32>, String),
) -> Result<(Facts, Diagnostics)> {
    let assembly = frame
        .assembly()
        .map_err(|_| invalid("missing settled page"))?;
    let addresses = assembly
        .addressing()
        .map_err(|_| invalid("missing image address state"))?;
    if addresses.origin().is_opaque()
        || !addresses
            .origin()
            .is_same_origin(&addresses.document_url().url_origin())
        || addresses.fallback_base() != addresses.document_url()
        || frame.output().pixels_per_point != 1.
        || !frame.layout_viewport_width().is_finite()
        || frame.layout_viewport_width() <= 0.
        || frame.output().shapes.len() > 512
    {
        return Err(invalid("invalid document or viewport"));
    }
    let mut css_urls = Vec::new();
    for source in addresses.css_sources() {
        if source.discovery().stats.hit_limit {
            return Err(invalid("CSS references incomplete"));
        }
        for reference in &source.discovery().references {
            let CssReferenceOutcome::Resolved { address, .. } = source.outcome(reference) else {
                return Err(invalid("CSS URL resolution"));
            };
            if css_urls.len() == 4 {
                return Err(invalid("CSS URL limit"));
            }
            css_urls.push(path(address.url(), listener)?);
        }
    }
    let images = frame
        .terminal_images()
        .ok_or_else(|| invalid("missing current terminal images"))?;
    let n = input.targets.len();
    if images.owners.len() != n {
        return Err(invalid("unexpected image owners"));
    }
    if !images
        .declarations
        .iter()
        .filter_map(|(id, _)| *id)
        .eq(images
            .owners
            .iter()
            .filter(|o| o.source != "VideoPoster")
            .map(|o| o.owner))
    {
        return Err(invalid(
            "current image declarations disagree with attachments",
        ));
    }
    complete(
        &images.snapshots,
        images
            .declarations
            .iter()
            .map(|(owner, n)| (owner.is_some(), *n)),
        n,
        images.media.len(),
        addresses.selected_base().is_some(),
    )?;
    let layout_debug = sizing(frame, n)?;
    let trace = frame
        .image_paint_snapshot()
        .ok_or_else(|| invalid("missing paint trace"))?;
    let mut paint_lines = trace.lines();
    require_line(&mut paint_lines, "image-paint v1 viewport-points")?;
    let mut sources = Vec::new();
    for line in images.snapshots[1].lines() {
        if line.trim_start().starts_with("source[") {
            sources.push(
                line.split_once("outcome=")
                    .and_then(|(_, v)| v.split_whitespace().next())
                    .ok_or_else(|| invalid("picture outcome"))?
                    .to_owned(),
            );
        }
        if line.contains("descriptor=width-deferred") {
            sources.push("width-deferred".into());
        }
    }
    if !images.media.is_empty() {
        for name in ["silent", "alternatives", "sound", "fallback"] {
            if geometry(frame, target(frame.document(), name)?)?.is_some() {
                return Err(invalid("unexpected media fallback box"));
            }
        }
    }
    let mut owners = Vec::new();
    for (i, (row, name)) in images.owners.iter().zip(input.targets).enumerate() {
        if target(frame.document(), name)? != row.owner
            || row.request.initiator_url() != Some(addresses.document_url())
            || !row
                .request
                .requesting_origin()
                .is_some_and(|origin| origin.is_same_origin(addresses.origin()))
        {
            return Err(invalid("wrong attachment or initiator"));
        }
        let layout = geometry(frame, row.owner)?.ok_or_else(|| invalid("missing replaced box"))?;
        let style = frame
            .element_styles()
            .iter()
            .find(|s| s.node_id() == row.owner)
            .ok_or_else(|| invalid("missing image style"))?
            .style();
        let line = paint_lines.next().ok_or_else(|| invalid("paint row"))?;
        let (paint, destination, clip) = painted(frame, row, uploads, line, i, layout)?;
        let original = path(row.request.original_url(), listener)?;
        let response = path(
            &row.response
                .response_url()
                .and_then(|u| u.as_ref().ok())
                .ok_or_else(|| invalid("missing final response"))?
                .url,
            listener,
        )?;
        let status = row
            .response
            .status()
            .ok_or_else(|| invalid("missing HTTP status"))?;
        let net::ResponseContentType::Parsed(mime) = row.response.content_type() else {
            return Err(invalid("missing response MIME"));
        };
        if row.response.declared_content_length()
            != net::DeclaredContentLength::Value(
                (row.delivered + usize::from(row.failure.is_some())) as u64,
            )
        {
            return Err(invalid("image length mismatch"));
        }
        let redirects = row
            .response
            .redirect_chain()
            .iter()
            .map(|hop| Ok((hop.status().code(), path(hop.target_url(), listener)?)))
            .collect::<Result<Vec<_>>>()?;
        let d = &row.decoder;
        owners.push(Owner {
            target: (*name).into(),
            selection: format!("{}[{}] {:?}", row.source, row.occurrence, row.candidate),
            density: row.density,
            presents: row.presents,
            operation: row.operation,
            visible: row.visible,
            original,
            redirects,
            response,
            status: status.code(),
            http_error: status.is_http_error(),
            mime: mime.mime_type().to_owned(),
            delivered: row.delivered,
            retained: row.retained,
            transport: row
                .failure
                .map_or_else(|| "Complete".into(), |e| format!("{e:?}")),
            attempts: d.attempts,
            signature: d.signature.as_deref().unwrap_or("-").into(),
            decoder: d.selected.as_deref().unwrap_or("-").into(),
            result: d.outcome.clone(),
            pixels: row.ratio,
            natural: row.natural,
            hints: row.dimensions.clone(),
            alt: row.alt.clone(),
            hint_axes: style.image_hint_axes(),
            computed: [computed(style.width())?, computed(style.height())?],
            layout,
            paint,
            destination,
            clip,
        });
    }
    finish_rows(
        paint_lines,
        &format!("seen={n} written={n} omitted=0 unplaced=0 unavailable=false"),
    )?;
    let meshes = frame
        .output()
        .shapes
        .iter()
        .filter(|s| matches!(&s.shape,Shape::Mesh(m) if m.texture_id!=TextureId::default()))
        .count();
    if meshes != owners.iter().filter(|o| o.paint == "drawn").count()
        || uploads.0.len()
            != owners
                .iter()
                .enumerate()
                .filter(|(i, o)| o.operation == *i && o.pixels.is_some())
                .count()
    {
        return Err(invalid("unattributed image texture or draw"));
    }
    let facts = Facts {
        version: 1,
        document: path(addresses.document_url(), listener)?,
        base: path(addresses.active_base(), listener)?,
        css_urls,
        pending: pending.0.clone(),
        sources,
        owners,
        media: images
            .media
            .iter()
            .map(|m| {
                format!(
                    "{} parent={:?} src={}/{:?} shadowed={} type={} media={} poster={:?}",
                    m.role,
                    m.parent,
                    m.input,
                    m.retrieval,
                    m.shadowed,
                    m.mime,
                    m.condition,
                    m.attachment
                )
            })
            .collect(),
    };
    facts.validate(input)?;
    let [
        discovery,
        selection,
        acquisition,
        decoding,
        intrinsic,
        media,
    ] = images.snapshots;
    Ok((
        facts,
        Diagnostics {
            layout_viewport_width: frame.layout_viewport_width(),
            output_scale: frame.output().pixels_per_point,
            discovery,
            selection,
            acquisition,
            decoding,
            intrinsic,
            media,
            pending_sizing: pending.1.clone(),
            sizing: layout_debug,
            paint: trace,
        },
    ))
}

pub(super) fn paint_outcome(
    line: &str,
    poster: bool,
    presents: bool,
    raster: Option<[u32; 2]>,
    counts: (usize, usize, usize, usize),
) -> Result<&'static str> {
    let outcome = match counts {
        (1, 0, 0, 0)
            if presents
                && raster.is_some()
                && line.contains(" Drawn ")
                && line.contains(&format!("raster={:?}", raster)) =>
        {
            "drawn"
        }
        (0, 0, 0, 0) if poster && line.contains(" transparent Failed(") => "transparent",
        (0, 1, 1, 2) if !poster && line.contains(" Failed(") => "placeholder",
        (0, 1, 1, 0) if !poster && !presents && line.contains(" Suppressed ") => "suppressed",
        _ => return Err(invalid("missing or unexpected paint shapes")),
    };
    Ok(outcome)
}
