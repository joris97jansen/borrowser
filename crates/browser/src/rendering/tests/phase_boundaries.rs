use crate::rendering::*;
use css::{Display, Length, LengthPercentage};
use gfx::paint::{PaintArtifact, PaintColor, PaintPhaseInput, PaintPrimitive, PaintSource};
use html::Node;
use layout::{LayoutPhaseInput, layout_document};

use super::support::*;

#[test]
fn render_phase_boundary_debug_snapshot_is_stable_for_simple_text_flow() {
    let mut page = page_with_dom(
        "<!doctype html><html style=\"display: inline;\"><head style=\"display: inline;\"><style style=\"display: inline;\">html { background-color: white; } p { color: red; }</style></head><body style=\"display: inline;\"><p style=\"display: inline;\">Hello</p></body></html>",
    );
    let pending = pending_for_simple_text_flow();

    let snapshot = render_phase_boundary_debug_snapshot(
        &mut page,
        &crate::input_state::DocumentInputState::default(),
        pending,
        320.0,
        &FixedTextMeasurer,
        None,
        false,
    )
    .expect("snapshot should build")
    .expect("document should produce a pipeline snapshot");
    let first = snapshot.to_debug_snapshot();
    let second = render_phase_boundary_debug_snapshot(
        &mut page,
        &crate::input_state::DocumentInputState::default(),
        pending_for_simple_text_flow(),
        320.0,
        &FixedTextMeasurer,
        None,
        false,
    )
    .expect("snapshot should rebuild deterministically")
    .expect("document should still produce a pipeline snapshot")
    .to_debug_snapshot();
    assert_eq!(first, second);
    assert!(
        first.contains("position=static flow=in-flow positioned-cb="),
        "render phase-boundary snapshots should expose Y5 positioned containing-block metadata"
    );
    assert_eq!(
        first,
        r#"version: 1
render-phase-boundaries
style-output:
  version: 1
  style-phase-output
  root-id: 0
  styled-nodes: 8
  node[0]: id=0 kind=document children=1 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
    node[1]: id=0 kind=element namespace=html name="html" children=2 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(255,255,255,255) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      node[2]: id=0 kind=element namespace=html name="head" children=1 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        node[3]: id=0 kind=element namespace=html name="style" children=1 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          node[4]: id=0 kind=text text="html { background-color: white; } p { color: red; }" children=0 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      node[5]: id=0 kind=element namespace=html name="body" children=1 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        node[6]: id=0 kind=element namespace=html name="p" children=1 style=display=inline overflow=visible position=static z-index=auto color=rgba(255,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          node[7]: id=0 kind=text text="Hello" children=0 style=display=inline overflow=visible position=static z-index=auto color=rgba(255,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
layout-input:
  version: 1
  layout-phase-input
  available-width: 320.00
  style-root-id: 0
  style-root: document
  style-nodes: 8
  has-replaced-info: false
layout-output:
  version: 1
  layout-phase-output
  viewport-width: 320.00
  document-rect: x=0.00 y=0.00 w=320.00 h=0.00
  layout-boxes: 8
  box[0]: box-id=b0 anchor-id=0 source=dom(0) node=document kind=block cb=none establishes-cb=yes position=static flow=in-flow positioned-cb=none establishes-positioned-cb=yes fc=none establishes-fc=block block-participation=root ifc=none establishes-ifc=no inline-participation=none rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
    box[1]: box-id=b1 anchor-id=0 source=dom(0) node=element("html") kind=block cb=b0 establishes-cb=yes position=static flow=in-flow positioned-cb=b0 establishes-positioned-cb=no fc=b0 establishes-fc=block block-participation=block-level ifc=none establishes-ifc=yes inline-participation=none rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=2 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(255,255,255,255) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      box[2]: box-id=b2 anchor-id=0 source=dom(0) node=element("head") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        box[3]: box-id=b3 anchor-id=0 source=dom(0) node=element("style") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          box[4]: box-id=b4 anchor-id=0 source=dom(0) node=text("html { background-color: white; } p { color: red; }") kind=block cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=text-run rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=0 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      box[5]: box-id=b5 anchor-id=0 source=dom(0) node=element("body") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        box[6]: box-id=b6 anchor-id=0 source=dom(0) node=element("p") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(255,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          box[7]: box-id=b7 anchor-id=0 source=dom(0) node=text("Hello") kind=block cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=text-run rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=0 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(255,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
paint-input:
  version: 1
  paint-phase-input
  layout-root-id: 0
  viewport-width: 320.00
  document-rect: x=0.00 y=0.00 w=320.00 h=0.00
    layout-boxes: 8
    box[0]: box-id=b0 anchor-id=0 source=dom(0) node=document kind=block cb=none establishes-cb=yes position=static flow=in-flow positioned-cb=none establishes-positioned-cb=yes fc=none establishes-fc=block block-participation=root ifc=none establishes-ifc=no inline-participation=none rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      box[1]: box-id=b1 anchor-id=0 source=dom(0) node=element("html") kind=block cb=b0 establishes-cb=yes position=static flow=in-flow positioned-cb=b0 establishes-positioned-cb=no fc=b0 establishes-fc=block block-participation=block-level ifc=none establishes-ifc=yes inline-participation=none rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=2 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(255,255,255,255) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        box[2]: box-id=b2 anchor-id=0 source=dom(0) node=element("head") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          box[3]: box-id=b3 anchor-id=0 source=dom(0) node=element("style") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
            box[4]: box-id=b4 anchor-id=0 source=dom(0) node=text("html { background-color: white; } p { color: red; }") kind=block cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=text-run rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=0 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        box[5]: box-id=b5 anchor-id=0 source=dom(0) node=element("body") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          box[6]: box-id=b6 anchor-id=0 source=dom(0) node=element("p") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(255,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
            box[7]: box-id=b7 anchor-id=0 source=dom(0) node=text("Hello") kind=block cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=text-run rect=x=0.00 y=0.00 w=320.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=0 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(255,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
orchestration:
  version: 1
  render-frame-execution-trace
  triggered-entry-points: 2
    - dom-publication-style-invalidated
    - stylesheet-set-changed
  style: phase=style kind=requested
    direct-triggers: 2
      - dom-publication-style-invalidated
      - stylesheet-set-changed
    cascaded-from: 0
  layout: phase=layout kind=requested
    direct-triggers: 0
    cascaded-from: 1
      - style
  paint: phase=paint kind=requested
    direct-triggers: 0
    cascaded-from: 1
      - layout
  frame-orchestration: phase=frame-orchestration kind=requested
    direct-triggers: 0
    cascaded-from: 1
      - style
  repaint-execution: scope=document
  semantic-phase-order: style -> layout -> paint
"#
    );
}

#[test]
fn processing_instruction_survives_style_but_produces_no_layout_or_paint_artifact() {
    let mut page = page_with_dom(
        "<!doctype html><html><body style=\"display:block\"><p style=\"display:inline\">before<?Exact-Target alpha ? beta?>after</p></body></html>",
    );
    let style_output = style_output_for_test(&mut page);
    let style_snapshot = style_output.to_debug_snapshot();
    assert!(
        style_snapshot
            .contains("kind=processing-instruction target=\"Exact-Target\" data=\"alpha ? beta\"")
    );

    let measurer = FixedTextMeasurer;
    let layout_output = layout_document(LayoutPhaseInput::from_style_output(
        &style_output,
        320.0,
        &measurer,
        None,
    ));
    let layout_snapshot = layout_output.to_debug_snapshot();
    assert!(!layout_snapshot.contains("processing-instruction"));
    assert!(layout_snapshot.contains("before"));
    assert!(layout_snapshot.contains("after"));

    let paint_input_snapshot = PaintPhaseInput::new(&layout_output).to_debug_snapshot();
    assert!(!paint_input_snapshot.contains("processing-instruction"));
    assert!(paint_input_snapshot.contains("before"));
    assert!(paint_input_snapshot.contains("after"));
}

#[test]
fn render_phase_boundary_debug_snapshot_is_stable_for_replaced_element_flow() {
    let mut page = page_with_dom(
        "<!doctype html><html style=\"display: inline;\"><head style=\"display: inline;\"><style style=\"display: inline;\">img { display: inline-block; }</style></head><body style=\"display: inline;\"><img src=\"hero.png\"></body></html>",
    );
    let warm_style = style_output_for_test(&mut page);
    drop(warm_style);

    let mut pending = PendingRenderWork::default();
    pending.push(render_invalidation_request(
        RenderInvalidationEntryPoint::ResourceStateChanged,
    ));
    pending.push(render_invalidation_request(
        RenderInvalidationEntryPoint::InputStateChanged,
    ));

    let snapshot = render_phase_boundary_debug_snapshot(
        &mut page,
        &crate::input_state::DocumentInputState::default(),
        pending,
        240.0,
        &FixedTextMeasurer,
        Some(&FixedReplacedInfo),
        true,
    )
    .expect("snapshot should build")
    .expect("document should produce a pipeline snapshot");
    let first = snapshot.to_debug_snapshot();
    let second = render_phase_boundary_debug_snapshot(
        &mut page,
        &crate::input_state::DocumentInputState::default(),
        pending_for_replaced_element_flow(),
        240.0,
        &FixedTextMeasurer,
        Some(&FixedReplacedInfo),
        true,
    )
    .expect("snapshot should rebuild deterministically")
    .expect("document should still produce a pipeline snapshot")
    .to_debug_snapshot();
    assert_eq!(first, second);
    assert!(
        first.contains("position=static flow=in-flow positioned-cb="),
        "render phase-boundary snapshots should expose Y5 positioned containing-block metadata"
    );
    assert_eq!(
        first,
        r#"version: 1
render-phase-boundaries
style-output:
  version: 1
  style-phase-output
  root-id: 0
  styled-nodes: 7
  node[0]: id=0 kind=document children=1 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
    node[1]: id=0 kind=element namespace=html name="html" children=2 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      node[2]: id=0 kind=element namespace=html name="head" children=1 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        node[3]: id=0 kind=element namespace=html name="style" children=1 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          node[4]: id=0 kind=text text="img { display: inline-block; }" children=0 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      node[5]: id=0 kind=element namespace=html name="body" children=1 style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        node[6]: id=0 kind=element namespace=html name="img" children=0 style=display=inline-block overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
layout-input:
  version: 1
  layout-phase-input
  available-width: 240.00
  style-root-id: 0
  style-root: document
  style-nodes: 7
  has-replaced-info: true
layout-output:
  version: 1
  layout-phase-output
  viewport-width: 240.00
  document-rect: x=0.00 y=0.00 w=240.00 h=0.00
  layout-boxes: 7
  box[0]: box-id=b0 anchor-id=0 source=dom(0) node=document kind=block cb=none establishes-cb=yes position=static flow=in-flow positioned-cb=none establishes-positioned-cb=yes fc=none establishes-fc=block block-participation=root ifc=none establishes-ifc=no inline-participation=none rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
    box[1]: box-id=b1 anchor-id=0 source=dom(0) node=element("html") kind=block cb=b0 establishes-cb=yes position=static flow=in-flow positioned-cb=b0 establishes-positioned-cb=no fc=b0 establishes-fc=block block-participation=block-level ifc=none establishes-ifc=yes inline-participation=none rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=2 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      box[2]: box-id=b2 anchor-id=0 source=dom(0) node=element("head") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        box[3]: box-id=b3 anchor-id=0 source=dom(0) node=element("style") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          box[4]: box-id=b4 anchor-id=0 source=dom(0) node=text("img { display: inline-block; }") kind=block cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=text-run rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=0 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      box[5]: box-id=b5 anchor-id=0 source=dom(0) node=element("body") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        box[6]: box-id=b6 anchor-id=0 source=dom(0) node=element("img") kind=replaced-inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=atomic-inline ifc=b1 establishes-ifc=no inline-participation=atomic-inline rect=x=0.00 y=0.00 w=64.00 h=32.00 overflow=policy=(inline=visible block=visible) clip=none children=0 marker=none replaced=img intrinsic=w=64.00px h=32.00px ratio=2.0000 style=display=inline-block overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
paint-input:
  version: 1
  paint-phase-input
  layout-root-id: 0
  viewport-width: 240.00
  document-rect: x=0.00 y=0.00 w=240.00 h=0.00
    layout-boxes: 7
    box[0]: box-id=b0 anchor-id=0 source=dom(0) node=document kind=block cb=none establishes-cb=yes position=static flow=in-flow positioned-cb=none establishes-positioned-cb=yes fc=none establishes-fc=block block-participation=root ifc=none establishes-ifc=no inline-participation=none rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
      box[1]: box-id=b1 anchor-id=0 source=dom(0) node=element("html") kind=block cb=b0 establishes-cb=yes position=static flow=in-flow positioned-cb=b0 establishes-positioned-cb=no fc=b0 establishes-fc=block block-participation=block-level ifc=none establishes-ifc=yes inline-participation=none rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=2 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        box[2]: box-id=b2 anchor-id=0 source=dom(0) node=element("head") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          box[3]: box-id=b3 anchor-id=0 source=dom(0) node=element("style") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
            box[4]: box-id=b4 anchor-id=0 source=dom(0) node=text("img { display: inline-block; }") kind=block cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=text-run rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=0 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
        box[5]: box-id=b5 anchor-id=0 source=dom(0) node=element("body") kind=inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=inline-level ifc=b1 establishes-ifc=no inline-participation=inline-container rect=x=0.00 y=0.00 w=240.00 h=0.00 overflow=policy=(inline=visible block=visible) clip=none children=1 marker=none replaced=none intrinsic=none style=display=inline overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
          box[6]: box-id=b6 anchor-id=0 source=dom(0) node=element("img") kind=replaced-inline cb=b1 establishes-cb=no position=static flow=in-flow positioned-cb=b1 establishes-positioned-cb=no fc=b1 establishes-fc=none block-participation=atomic-inline ifc=b1 establishes-ifc=no inline-participation=atomic-inline rect=x=0.00 y=0.00 w=64.00 h=32.00 overflow=policy=(inline=visible block=visible) clip=none children=0 marker=none replaced=img intrinsic=w=64.00px h=32.00px ratio=2.0000 style=display=inline-block overflow=visible position=static z-index=auto color=rgba(0,0,0,255) background=rgba(0,0,0,0) font-size=16.00px width=auto height=auto margin=[0.00,0.00,0.00,0.00] padding=[0.00,0.00,0.00,0.00] border=[0.00,0.00,0.00,0.00]
orchestration:
  version: 1
  render-frame-execution-trace
  triggered-entry-points: 3
    - resource-state-changed
    - input-state-changed
    - viewport-changed
  style: phase=style kind=materialized-from-retained-artifacts
    direct-triggers: 0
    cascaded-from: 0
  layout: phase=layout kind=requested
    direct-triggers: 2
      - resource-state-changed
      - viewport-changed
    cascaded-from: 0
  paint: phase=paint kind=requested
    direct-triggers: 2
      - resource-state-changed
      - input-state-changed
    cascaded-from: 1
      - layout
  frame-orchestration: phase=frame-orchestration kind=requested
    direct-triggers: 3
      - resource-state-changed
      - input-state-changed
      - viewport-changed
    cascaded-from: 0
  repaint-execution: scope=document
  semantic-phase-order: style -> layout -> paint
"#
    );
}

#[test]
fn render_phase_boundary_debug_snapshot_preserves_non_zero_dom_identity_across_handoffs() {
    let mut page = page_with_node(doc_with_explicit_ids());

    let warm_style = style_output_for_test(&mut page);
    assert_eq!(warm_style.root().node_id, html::internal::Id(1));

    let paragraph = find_styled_node_id(warm_style.root(), html::internal::Id(4))
        .expect("paragraph styled node");
    assert!(matches!(paragraph.node, Node::Element { element } if element.name() == "p"));
    drop(warm_style);

    let style_output = style_output_for_test(&mut page);
    let layout_input =
        LayoutPhaseInput::from_style_output(&style_output, 360.0, &FixedTextMeasurer, None);
    assert_eq!(layout_input.style_root().node_id, html::internal::Id(1));

    let layout_output = layout_document(layout_input);
    assert_eq!(layout_output.root().node_id(), html::internal::Id(1));
    let paragraph_box = find_layout_box_by_id(layout_output.root(), html::internal::Id(4))
        .expect("paragraph layout box");
    assert_eq!(paragraph_box.node_id(), html::internal::Id(4));

    let paint_input = PaintPhaseInput::new(&layout_output);
    assert_eq!(paint_input.layout_root().node_id(), html::internal::Id(1));
    drop(style_output);

    let snapshot = render_phase_boundary_debug_snapshot(
        &mut page,
        &crate::input_state::DocumentInputState::default(),
        PendingRenderWork::default(),
        360.0,
        &FixedTextMeasurer,
        None,
        false,
    )
    .expect("snapshot should build")
    .expect("document should produce a pipeline snapshot")
    .to_debug_snapshot();

    assert!(snapshot.contains("root-id: 1"));
    assert!(snapshot.contains("style-root-id: 1"));
    assert!(snapshot.contains("layout-root-id: 1"));
    assert!(snapshot.contains("id=4 kind=element namespace=html name=\"p\""));
    assert!(snapshot.contains("anchor-id=4 source=dom(4) node=element(\"p\")"));
}

#[test]
fn style_to_layout_handoff_uses_explicit_phase_output_models() {
    let mut page = page_with_dom(
        "<!doctype html><html><head><style>p { color: red; }</style></head><body><p>Hello</p></body></html>",
    );
    let style_output = style_output_for_test(&mut page);
    let paragraph = find_styled_element(style_output.root(), "p").expect("paragraph");
    let measurer = FixedTextMeasurer;

    let layout_input = LayoutPhaseInput::from_style_output(&style_output, 320.0, &measurer, None);
    assert!(std::ptr::eq(layout_input.style_root(), style_output.root()));
    assert_eq!(layout_input.available_width(), 320.0);

    let layout_output = layout_document(layout_input);
    let layout_root = layout_output.root();
    let paragraph_box =
        find_layout_box_by_id(layout_root, paragraph.node_id).expect("paragraph layout box");
    assert_eq!(layout_output.document_rect(), layout_root.rect);
    assert_eq!(layout_output.viewport_width(), 320.0);
    assert_eq!(layout_root.node_id(), style_output.root().node_id);
    assert_eq!(paragraph_box.node_id(), paragraph.node_id);
}

#[test]
fn runtime_style_phase_applies_minimal_ua_display_defaults() {
    let mut page = page_with_dom(
        "<!doctype html><html><head><title>Hidden</title><meta name=\"x\" content=\"y\"><link rel=\"stylesheet\" href=\"missing.css\"><style>p { color: red; }</style><script>hidden()</script></head><body><p>Hello <span>world</span></p><ul><li>One</li></ul><input><button>Go</button><textarea>Text</textarea></body></html>",
    );
    let style_output = style_output_for_test(&mut page);

    assert_eq!(
        styled_element_display(style_output.root(), "html"),
        Display::Block
    );
    assert_eq!(
        styled_element_display(style_output.root(), "body"),
        Display::Block
    );
    assert_eq!(
        styled_element_display(style_output.root(), "p"),
        Display::Block
    );
    assert_eq!(
        styled_element_display(style_output.root(), "span"),
        Display::Inline
    );
    assert_eq!(
        styled_element_display(style_output.root(), "li"),
        Display::ListItem
    );
    assert_eq!(
        styled_element_display(style_output.root(), "button"),
        Display::InlineBlock
    );
    assert_eq!(
        styled_element_display(style_output.root(), "input"),
        Display::InlineBlock
    );
    assert_eq!(
        styled_element_display(style_output.root(), "textarea"),
        Display::InlineBlock
    );
    assert_eq!(
        styled_element_display(style_output.root(), "head"),
        Display::None
    );
    assert_eq!(
        styled_element_display(style_output.root(), "title"),
        Display::None
    );
    assert_eq!(
        styled_element_display(style_output.root(), "meta"),
        Display::None
    );
    assert_eq!(
        styled_element_display(style_output.root(), "link"),
        Display::None
    );
    assert_eq!(
        styled_element_display(style_output.root(), "style"),
        Display::None
    );
    assert_eq!(
        styled_element_display(style_output.root(), "script"),
        Display::None
    );

    let measurer = FixedTextMeasurer;
    let layout_output = layout_document(LayoutPhaseInput::from_style_output(
        &style_output,
        320.0,
        &measurer,
        None,
    ));

    assert!(
        layout_output.content_height() > 0.0,
        "minimal UA display defaults should let ordinary body text produce visible layout"
    );

    let layout_snapshot = layout_output.to_debug_snapshot();
    assert!(!layout_snapshot.contains("node=element(\"head\")"));
    assert!(!layout_snapshot.contains("node=element(\"title\")"));
    assert!(!layout_snapshot.contains("node=element(\"meta\")"));
    assert!(!layout_snapshot.contains("node=element(\"link\")"));
    assert!(!layout_snapshot.contains("node=element(\"style\")"));
    assert!(!layout_snapshot.contains("node=element(\"script\")"));
    assert!(!layout_snapshot.contains("Hidden"));
    assert!(!layout_snapshot.contains("p { color: red; }"));
    assert!(!layout_snapshot.contains("hidden()"));

    let paint_artifact =
        PaintArtifact::from_phase_input(PaintPhaseInput::new(&layout_output), &measurer);
    let paint_snapshot = paint_artifact.to_debug_snapshot();
    assert!(!paint_snapshot.contains("Hidden"));
    assert!(!paint_snapshot.contains("hidden()"));
}

#[test]
fn parser_created_template_contents_remain_materialized_but_inert_to_render_pipeline() {
    let mut page = page_with_dom(
        "<!doctype html><html><head></head><body><template><style>p { color: red; }</style><link rel=stylesheet href=inert.css><img src=inert.png><input value=inert><p>Inert words</p></template><p>Active words</p></body></html>",
    );

    let inert_node_count = {
        fn find_template(node: &Node) -> Option<&Node> {
            if node.element().is_some_and(|element| {
                element.name() == "template" && html::internal::template_contents(node).is_some()
            }) {
                return Some(node);
            }
            node.children()?.iter().find_map(find_template)
        }

        fn count_nodes(node: &Node) -> usize {
            let mut count = 1;
            if let Some(children) = node.children() {
                for child in children {
                    count += count_nodes(child);
                }
            }
            count
        }

        let template = find_template(page.dom.as_deref().expect("materialized DOM"))
            .expect("parser-created template host");
        let contents = html::internal::template_contents(template).expect("template contents");
        assert!(
            template.children().expect("ordinary children").is_empty(),
            "template host has no ordinary children"
        );
        assert_eq!(
            html::internal::fragment_kind(contents),
            html::internal::ParserCreatedFragmentKind::TemplateContents
        );
        1 + html::internal::fragment_children(contents)
            .iter()
            .map(count_nodes)
            .sum::<usize>()
    };

    assert!(
        inert_node_count >= 7,
        "full template model should remain materialized"
    );
    assert_eq!(page.css_stylesheets().len(), 0);
    page.update_visible_text_cache();
    assert_eq!(page.visible_text_cache, "Active words\n\n");

    let style_output = style_output_for_test(&mut page);
    let style_snapshot = style_output.to_debug_snapshot();
    assert!(style_snapshot.contains("name=\"template\""));
    assert!(!style_snapshot.contains("Inert words"));
    assert!(style_snapshot.contains("Active words"));

    let measurer = FixedTextMeasurer;
    let layout_output = layout_document(LayoutPhaseInput::from_style_output(
        &style_output,
        320.0,
        &measurer,
        None,
    ));
    let layout_snapshot = layout_output.to_debug_snapshot();
    assert!(!layout_snapshot.contains("element(\"template\")"));
    assert!(!layout_snapshot.contains("Inert words"));
    assert!(layout_snapshot.contains("Active words"));

    let paint_input_snapshot = PaintPhaseInput::new(&layout_output).to_debug_snapshot();
    assert!(!paint_input_snapshot.contains("element(\"template\")"));
    assert!(!paint_input_snapshot.contains("Inert words"));
    assert!(paint_input_snapshot.contains("Active words"));
}

#[test]
fn runtime_ua_display_defaults_are_author_and_inline_overridable() {
    let mut page = page_with_dom(
        "<!doctype html><html><head><style>p { display: inline; } head, title { display: block; } title { width: 120px; height: 20px; background-color: #123456; }</style><title>Shown title</title></head><body><p id=\"author\">Author</p><div style=\"display: inline-block;\">Inline</div></body></html>",
    );
    let style_output = style_output_for_test(&mut page);

    assert_eq!(
        styled_element_display(style_output.root(), "p"),
        Display::Inline
    );
    assert_eq!(
        styled_element_display(style_output.root(), "div"),
        Display::InlineBlock
    );
    assert_eq!(
        styled_element_display(style_output.root(), "head"),
        Display::Block
    );
    assert_eq!(
        styled_element_display(style_output.root(), "title"),
        Display::Block
    );
    let title_style = &find_styled_element(style_output.root(), "title")
        .expect("title must exist in the structured style output")
        .style;
    assert_eq!(
        title_style.width(),
        Some(LengthPercentage::Length(Length::Px(120.0)))
    );
    assert_eq!(title_style.background_color(), (0x12, 0x34, 0x56, 0xff));

    let measurer = FixedTextMeasurer;
    let layout_output = layout_document(LayoutPhaseInput::from_style_output(
        &style_output,
        320.0,
        &measurer,
        None,
    ));
    let layout_snapshot = layout_output.to_debug_snapshot();

    assert!(layout_snapshot.contains("node=element(\"title\")"));
    assert!(layout_snapshot.contains("text(\"Shown title\")"));
    let title_layout = find_layout_box_by_element_name(layout_output.root(), "title")
        .expect("author-overridden title must generate a layout box");
    assert_eq!(title_layout.rect.width, 120.0);

    let title_source = PaintSource {
        box_id: title_layout.box_id().index(),
        node_id: title_layout.node_id(),
        anonymous: title_layout.is_anonymous(),
    };
    let paint_artifact =
        PaintArtifact::from_phase_input(PaintPhaseInput::new(&layout_output), &measurer);
    let title_paint_node = paint_artifact
        .tree()
        .node_for_source(title_source)
        .expect("semantic paint-tree traversal must retain the layout-visible title");
    assert!(title_paint_node.primitives().iter().any(|primitive| {
        matches!(
            primitive,
            PaintPrimitive::Background(background)
                if background.source == title_source
                    && background.color == PaintColor::from_rgba((0x12, 0x34, 0x56, 0xff))
        )
    }));
    assert!(
        !title_paint_node.children().is_empty(),
        "semantic paint-tree traversal must retain the layout-visible title subtree"
    );
    assert!(
        paint_artifact
            .stacking_contexts()
            .root()
            .items()
            .iter()
            .any(|item| item.source() == title_source),
        "stacking-context traversal must retain the layout-visible title"
    );
}

#[test]
fn authored_stylesheet_reporting_excludes_built_in_ua_styles() {
    let page = page_with_dom(
        "<!doctype html><html><head><style>p { display: inline; }</style></head><body><p>Hello</p></body></html>",
    );

    assert_eq!(
        page.css_stylesheets().len(),
        1,
        "authored stylesheet reporting must not include the built-in UA stylesheet"
    );
}

#[test]
fn layout_to_paint_handoff_wraps_layout_phase_output_without_reinterpretation() {
    let mut page = page_with_dom(
        "<!doctype html><html><head><style>p { color: red; }</style></head><body><p>Hello</p></body></html>",
    );
    let style_output = style_output_for_test(&mut page);
    let measurer = FixedTextMeasurer;
    let layout_output = layout_document(LayoutPhaseInput::from_style_output(
        &style_output,
        480.0,
        &measurer,
        None,
    ));

    let paint_input = PaintPhaseInput::new(&layout_output);
    assert!(std::ptr::eq(paint_input.layout(), &layout_output));
    assert!(std::ptr::eq(
        paint_input.layout_root(),
        layout_output.root()
    ));
    assert_eq!(
        paint_input.layout().document_rect(),
        layout_output.document_rect()
    );
    assert_eq!(
        paint_input.layout_root().node_id(),
        layout_output.root().node_id()
    );
}

#[test]
fn aq5_actual_layout_and_visible_outline_use_finite_screen_pixels() {
    use environment::{CssViewportSize, DevicePixelRatio, RenderingEnvironment, RenderingTarget};
    for (width, css, expected_width, expected_outline) in [
        (800., "width:10vw;outline:solid red 1vh", 80., 6.),
        (600., "width:10vw;outline:solid red 1vh", 60., 6.),
        (
            100.,
            "width:20px;padding-left:2e38vw;padding-right:2e38vw;margin-left:-2e38vw;margin-right:2e38vw;outline:solid red 2e38vw",
            33554452.,
            16777216.,
        ),
    ] {
        let mut page = page_with_dom(&format!(
            "<!doctype html><style>div{{display:block;height:20px;{css}}}</style><div></div>"
        ));
        page.update_environment(RenderingEnvironment {
            viewport: CssViewportSize::new(width, 600.).unwrap(),
            dpr: DevicePixelRatio::new(2.).unwrap(),
            target: RenderingTarget::Screen,
            color_bits: None,
        })
        .unwrap();
        let style = style_output_for_test(&mut page);
        let measurer = FixedTextMeasurer;
        let output = layout_document(LayoutPhaseInput::from_style_output(
            &style, 320., &measurer, None,
        ));
        let layout = find_layout_box_by_element_name(output.root(), "div").unwrap();
        assert_eq!(layout.rect.width, expected_width);
        let source = PaintSource {
            box_id: layout.box_id().index(),
            node_id: layout.node_id(),
            anonymous: layout.is_anonymous(),
        };
        let artifact = PaintArtifact::from_phase_input(PaintPhaseInput::new(&output), &measurer);
        let node = artifact.tree().node_for_source(source).unwrap();
        let outline = node
            .post_primitives()
            .iter()
            .find_map(|p| match p {
                PaintPrimitive::Outline(o) => Some(o),
                _ => None,
            })
            .unwrap();
        assert_eq!(outline.width, expected_outline);
        assert_eq!(outline.source, source);
        assert_eq!(
            outline.outer_rect.width,
            layout.rect.width + 2. * expected_outline
        );
        for r in [layout.rect, outline.outer_rect, outline.border_rect] {
            assert!(
                [r.x, r.y, r.width, r.height, r.x + r.width, r.y + r.height]
                    .into_iter()
                    .all(f32::is_finite)
            );
        }
    }
}
