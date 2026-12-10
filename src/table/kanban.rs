//! 看板视图: the view's records as cards under the options of a 单选 / 多选 / 人员
//! field (`ViewOpts::stack`), a card dragged from one column to another taking that
//! column's option. Filters, sorts and hidden fields are the view's as in the grid.

use super::style::*;
use super::*;
use crate::ui::ui_text;

/// A card carried to another column: GPUI's drag payload, drawn as the card lifted.
#[derive(Clone)]
pub(crate) struct CardDrag {
    pub rec: RecId,
    pub title: String,
    pub width: f32,
}

impl Render for CardDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(self.width)).p(px(10.)).rounded(px(8.))
            .bg(crate::theme::raised(Theme::bg_body())).shadow(crate::design::shadow::toast()).opacity(0.96)
            .font_family(crate::theme::ui_family()).text_size(px(text_sm())).text_color(Theme::text())
            .child(ui_text(self.title.clone()))
    }
}

fn stack_field<'a>(t: &'a Table, view: &View) -> Option<&'a Field> {
    view.opts.stack.and_then(|id| t.field(id)).filter(|f| matches!(f.ty, FieldType::SingleSelect | FieldType::MultiSelect | FieldType::Person))
}

/// The option a column stands for: its name (`未分组` for none) and palette slot.
fn column(f: &Field, opt: Option<OptId>) -> (String, u8) {
    match opt.and_then(|id| f.option(id)) {
        Some(o) => (o.name.clone(), o.color),
        None => (crate::settings::label("未分组"), 0),
    }
}

/// The value a card put in this column takes.
fn value_for(opt: Option<OptId>) -> Value {
    match opt { Some(id) => Value::Select(vec![id]), None => Value::Empty }
}

pub(crate) fn render(v: &TableView, base: &Base, t: &Table, view: &View, window: &mut Window, cx: &Context<TableView>) -> AnyElement {
    let Some(f) = stack_field(t, view) else {
        return div().size_full().flex().items_center().justify_center().p(px(24.))
            .child(div().max_w(px(420.)).text_center().text_color(Theme::text_caption())
                .child(crate::settings::label("看板视图需要一个单选、多选或人员字段：在视图菜单里选择分组字段")))
            .into_any_element();
    };
    let fid = f.id;
    let cols = query::kanban(base, t, view);
    let scroll = v.kanban_scroll.clone();
    let primary = t.primary().map(|f| f.id);
    let extra: Vec<FieldId> = t.ordered_fields(view).iter()
        .filter(|x| !view.opts.hidden.contains(&x.id) && x.id != fid && Some(x.id) != primary).map(|x| x.id).take(3).collect();
    let mut row = div().id("tb-kanban").size_full().flex().gap(px(12.)).p(px(12.)).overflow_x_scroll().track_scroll(&scroll).items_stretch();
    for (opt, recs) in cols {
        let (name, color) = column(f, opt);
        let n = recs.len();
        let add = {
            let fid = fid;
            let opt = opt;
            div().id(("tb-kb-add", opt.map(|o| o as usize).unwrap_or(usize::MAX))).h(px(30.)).mx(px(6.)).mb(px(6.)).flex_none().flex().items_center().gap(px(6.)).px(px(6.)).rounded(px(6.)).cursor_pointer()
                .hover(|s| s.bg(Theme::fill_hover())).text_color(Theme::text_caption())
                .child(icon("plus", 14., Theme::icon()))
                .child(crate::settings::label("添加记录"))
                .on_click(cx.listener(move |v, _, window, cx| {
                    let tid = v.table;
                    let with: Vec<(FieldId, Value)> = if matches!(value_for(opt), Value::Empty) { vec![] } else { vec![(fid, value_for(opt))] };
                    let ids = v.edit(cx, |d| d.add_records(tid, None, 1, &with));
                    if let Some(id) = ids.first() { v.expanded = Some(*id); window.focus(&v.focus, cx); }
                    cx.notify();
                }))
        };
        let mut cards = div().id(("tb-kb-cards", opt.map(|o| o as usize).unwrap_or(usize::MAX))).flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(8.)).px(px(6.)).pb(px(6.));
        for i in recs {
            let r = &t.records[i];
            let title = t.title(r);
            let rid = r.id;
            let card = {
                let mut c = div().id(("tb-kb-card", rid as usize)).w_full().p(px(10.)).rounded(px(8.)).flex().flex_col().gap(px(4.)).cursor_pointer()
                    .bg(crate::theme::raised(Theme::bg_body())).shadow(crate::design::shadow::sheet())
                    .hover(|s| s.bg(Theme::fill_hover()))
                    .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(text_sm())).text_color(Theme::text()).child(ui_text(if title.is_empty() { crate::settings::label("未命名记录") } else { title.clone() })));
                for eid in &extra {
                    let Some(ef) = t.field(*eid) else { continue };
                    let val = field::display_in(base, ef, r.get(*eid));
                    if val.is_empty() { continue; }
                    c = c.child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(text_xs())).text_color(Theme::text_caption())
                        .child(format!("{}：{}", ef.name, val)));
                }
                c.on_click(cx.listener(move |v, _, _, cx| { v.expanded = Some(rid); cx.notify(); }))
                    .on_drag(CardDrag { rec: rid, title: title.clone(), width: 240. }, |d, _, _, cx| cx.new(|_| d.clone()))
            };
            cards = cards.child(card);
        }
        let col = div().id(("tb-kb-col", opt.map(|o| o as usize).unwrap_or(usize::MAX)))
            .w(px(264.)).flex_none().h_full().flex().flex_col().rounded(px(10.)).bg(Theme::fill_hover()).overflow_hidden()
            .child(div().flex_none().h(px(38.)).mx(px(10.)).flex().items_center().gap(px(8.))
                .child(div().size(px(9.)).flex_none().rounded_full().bg(tag_colors(color).0))
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::MEDIUM).text_size(px(13.)).child(ui_text(name)))
                .child(div().flex_none().text_size(px(12.)).text_color(Theme::text_caption()).child(n.to_string())))
            .child(cards)
            .child(add)
            // a card let go here takes this column's option
            .on_drop(cx.listener(move |v, d: &CardDrag, _, cx| {
                v.apply_cells(vec![(d.rec, fid, value_for(opt))], cx);
                cx.notify();
            }));
        row = row.child(col);
    }
    row.into_any_element()
}
