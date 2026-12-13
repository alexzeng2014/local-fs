//! 日历视图: a month of the view's records, each on its 日期 field's day; a click on a
//! day's empty space adds a record on it, a card opens the record. Filters and sorts
//! are the view's, as in the grid.

use super::style::*;
use super::*;
use crate::ui::ui_text;

fn date_field<'a>(t: &'a Table, view: &View) -> Option<&'a Field> {
    view.opts.date.and_then(|id| t.field(id)).filter(|f| f.ty.is_date())
        .or_else(|| t.fields.iter().find(|f| f.ty.is_date() && !f.ty.computed()))
}

pub(crate) fn render(v: &TableView, base: &Base, t: &Table, view: &View, _window: &mut Window, cx: &Context<TableView>) -> AnyElement {
    let _ = base;
    let Some(f) = date_field(t, view) else {
        return div().size_full().flex().items_center().justify_center().p(px(24.))
            .child(div().max_w(px(420.)).text_center().text_color(Theme::text_caption())
                .child(crate::settings::label("日历视图需要一个日期字段：在视图菜单里选择日期字段")))
            .into_any_element();
    };
    let fid = f.id;
    let (year, month) = v.cal;
    let first = crate::time::weekday(year, month, 1) as i64;
    let days = crate::time::days_in_month(year, month) as i64;
    let (ty, tm, td, ..) = field::date_parts(field::today());
    // what falls on each day of this month
    let mut by_day: HashMap<u32, Vec<usize>> = HashMap::new();
    for &i in &v.result.records {
        if let Value::Date(ms) = t.records[i].get(fid) {
            let (y, m, d, ..) = field::date_parts(*ms);
            if (y, m) == (year, month) { by_day.entry(d).or_default().push(i); }
        }
    }
    let head = {
        let nav = |id: &'static str, glyph: &'static str, by: i32| {
            div().id(id).size(px(26.)).rounded(px(5.)).flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(Theme::fill_hover()))
                .child(icon(glyph, 15., Theme::icon()))
                .on_click(cx.listener(move |v, _, _, cx| {
                    let m = v.cal.1 as i32 - 1 + by;
                    v.cal = (v.cal.0 + m.div_euclid(12) as i64, m.rem_euclid(12) as u32 + 1);
                    cx.notify();
                }))
        };
        div().flex_none().h(px(40.)).px(px(14.)).flex().items_center().gap(px(8.))
            .child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(format!("{year}年{month}月")))
            .child(nav("tb-cal-prev", "chevron-left", -1)).child(nav("tb-cal-next", "chevron-right", 1))
            .child(div().flex_1())
            .child(crate::design::Button::ghost("tb-cal-today").sized(crate::design::ButtonSize::Xs).label(crate::settings::label("今天"))
                .on_click(cx.listener(|v, _, _, cx| { let (y, m, ..) = field::date_parts(field::today()); v.cal = (y, m); cx.notify(); })))
    };
    let mut weeks = div().flex_1().min_h_0().flex().flex_col().px(px(10.)).pb(px(10.)).gap(px(4.));
    weeks = weeks.child(div().flex_none().flex().children(["一", "二", "三", "四", "五", "六", "日"].into_iter().map(|w| {
        div().flex_1().min_w_0().px(px(6.)).text_size(px(text_xs())).text_color(Theme::text_placeholder()).child(w)
    })));
    let weeks_n = ((first + days + 6) / 7).max(5);
    for week in 0..weeks_n {
        let mut row = div().flex_1().min_h_0().flex().gap(px(4.));
        for wd in 0..7 {
            let d = week * 7 + wd - first + 1;
            if d < 1 || d > days {
                row = row.child(div().flex_1().min_w_0().rounded(px(6.)).bg(Theme::fill_hover().opacity(0.35)));
                continue;
            }
            let d = d as u32;
            let today = (year, month, d) == (ty, tm, td);
            let mut cell = div().id(("tb-cal-day", d as usize)).flex_1().min_w_0().min_h_0().rounded(px(6.)).p(px(5.)).flex().flex_col().gap(px(3.))
                .border_1().border_color(Theme::line_divider()).cursor_pointer().hover(|s| s.bg(Theme::fill_hover()))
                .when(today, |x| x.border_color(crate::design::color::primary()))
                .child(div().flex_none().flex().items_center().gap(px(4.))
                    .child(div().flex_1().text_size(px(text_xs())).text_color(if today { crate::design::color::primary() } else { Theme::text_caption() }).child(format!("{d}")))
                    .when(by_day.get(&d).is_some_and(|v| !v.is_empty()), |x| x.child(div().text_size(px(10.)).text_color(Theme::text_placeholder()).child(by_day.get(&d).map_or(0, |v| v.len()).to_string()))))
                .on_click(cx.listener(move |v, _, window, cx| {
                    let tid = v.table;
                    let ids = v.edit(cx, |doc| doc.add_records(tid, None, 1, &[(fid, Value::Date(field::date_ms(year, month, d, 9, 0)))]));
                    if let Some(id) = ids.first() { v.expanded = Some(*id); window.focus(&v.focus, cx); }
                    cx.notify();
                }));
            for &i in by_day.get(&d).into_iter().flatten().take(3) {
                let rec = &t.records[i];
                let title = t.title(rec);
                let rid = rec.id;
                cell = cell.child(div().id(("tb-cal-rec", rid as usize)).flex_none().px(px(4.)).py(px(2.)).rounded(px(4.)).bg(Theme::primary_fill_1())
                    .overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(text_xs())).cursor_pointer()
                    .child(ui_text(if title.is_empty() { crate::settings::label("未命名记录") } else { title }))
                    .on_click(cx.listener(move |v, _, _, cx| { cx.stop_propagation(); v.expanded = Some(rid); cx.notify(); })));
            }
            let more = by_day.get(&d).map_or(0, |v| v.len().saturating_sub(3));
            if more > 0 { cell = cell.child(div().flex_none().text_size(px(10.)).text_color(Theme::text_placeholder()).child(format!("+{more}"))); }
            row = row.child(cell);
        }
        weeks = weeks.child(row);
    }
    div().size_full().flex().flex_col().child(head).child(weeks).into_any_element()
}
