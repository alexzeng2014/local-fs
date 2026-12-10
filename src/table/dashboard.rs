//! 仪表盘: the view's records as number cards (记录数, and a 数值字段's 合计/平均) and a
//! bar chart grouped by a field. The view's filters apply; the fields are chosen in the
//! view menu (`ViewOpts::measure` / `dimension`).

use super::style::*;
use super::*;

fn numeric(ty: FieldType) -> bool {
    matches!(ty, FieldType::Number | FieldType::Currency | FieldType::Progress | FieldType::Rating | FieldType::AutoNumber | FieldType::Formula)
}

fn number_of(_base: &Base, _f: &Field, v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => Some(*n),
        Value::Text(s) => field::parse_number(s),
        _ => None,
    }
}

/// A value as a bar-chart category: an option's name, a date's month, or the text.
fn category(base: &Base, f: &Field, v: &Value) -> String {
    match (f.ty, v) {
        (FieldType::SingleSelect | FieldType::MultiSelect | FieldType::Person, Value::Select(ids)) => ids.first().and_then(|id| f.option(*id)).map(|o| o.name.clone()).unwrap_or_else(|| crate::settings::label("未分组")),
        (FieldType::Checkbox, Value::Bool(b)) => crate::settings::label(if *b { "是" } else { "否" }),
        (ty, Value::Date(ms)) if ty.is_date() => { let (y, m, ..) = field::date_parts(*ms); format!("{y}-{m:02}") }
        (_, Value::Empty) => crate::settings::label("未填写"),
        _ => field::display_in(base, f, v),
    }
}

pub(crate) fn render(v: &TableView, base: &Base, t: &Table, view: &View, _window: &mut Window, cx: &Context<TableView>) -> AnyElement {
    let _ = cx;
    let n = v.result.records.len();
    let measure = view.opts.measure.and_then(|id| t.field(id)).filter(|f| numeric(f.ty) || f.ty == FieldType::Formula);
    let dimension = view.opts.dimension.and_then(|id| t.field(id))
        .or_else(|| view.opts.groups.first().and_then(|g| t.field(g.field)))
        .or_else(|| t.fields.iter().find(|f| matches!(f.ty, FieldType::SingleSelect | FieldType::MultiSelect | FieldType::Person)));
    let values = |f: &Field| -> Vec<f64> {
        v.result.records.iter().filter_map(|&i| number_of(base, f, t.records[i].get(f.id))).collect()
    };
    let card = |id: &'static str, title: String, value: String, hint: String| {
        div().id(id).flex_1().min_w(px(180.)).p(px(14.)).rounded(px(10.)).bg(crate::theme::raised(Theme::bg_body())).shadow(crate::design::shadow::sheet())
            .flex().flex_col().gap(px(4.))
            .child(div().text_size(px(text_xs())).text_color(Theme::text_caption()).child(title))
            .child(div().text_size(px(26.)).font_weight(FontWeight::MEDIUM).text_color(Theme::text()).child(value))
            .child(div().text_size(px(text_xs())).text_color(Theme::text_placeholder()).child(hint))
    };
    let mut cards = div().flex_none().flex().gap(px(12.)).flex_wrap()
        .child(card("tb-dash-n", crate::settings::label("记录数"), n.to_string(), crate::settings::label("按当前筛选")));
    if let Some(f) = measure {
        let nums = values(f);
        let sum: f64 = nums.iter().sum();
        let avg = if nums.is_empty() { 0. } else { sum / nums.len() as f64 };
        cards = cards
            .child(card("tb-dash-sum", format!("{} · {}", f.name, crate::settings::label("合计")), field::format_number(sum, f), crate::settings::label("当前视图的数值之和")))
            .child(card("tb-dash-avg", format!("{} · {}", f.name, crate::settings::label("平均")), field::format_number(avg, f), crate::settings::label("当前视图里有值的记录")));
    }
    // the bars: each category, its count and its 合计 (when a measure is picked)
    let mut rows: Vec<(String, usize, f64)> = vec![];
    if let Some(d) = dimension {
        let mut at: HashMap<String, (usize, f64)> = HashMap::new();
        for &i in &v.result.records {
            let r = &t.records[i];
            let k = category(base, d, r.get(d.id));
            let e = at.entry(k).or_insert((0, 0.));
            e.0 += 1;
            if let Some(m) = measure { if let Some(x) = number_of(base, m, r.get(m.id)) { e.1 += x; } }
        }
        rows = at.into_iter().map(|(k, (c, s))| (k, c, s)).collect();
        rows.sort_by(|a, b| if measure.is_some() { b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal) } else { b.1.cmp(&a.1) });
        rows.truncate(10);
    }
    let max = rows.iter().map(|r| if measure.is_some() { r.2 } else { r.1 as f64 }).fold(0., f64::max).max(1.);
    let mut chart = div().flex_none().flex().flex_col().gap(px(6.)).p(px(14.)).rounded(px(10.)).bg(crate::theme::raised(Theme::bg_body())).shadow(crate::design::shadow::sheet())
        .child(div().flex().items_center().gap(px(8.))
            .child(div().text_size(px(text_sm())).font_weight(FontWeight::MEDIUM).child(dimension.map(|d| format!("{} · {}", crate::settings::label("按"), d.name)).unwrap_or_else(|| crate::settings::label("柱状图"))))
            .child(div().flex_1())
            .child(div().text_size(px(text_xs())).text_color(Theme::text_placeholder())
                .child(measure.map(|m| format!("{} · {}", crate::settings::label("数值"), m.name)).unwrap_or_else(|| crate::settings::label("计数")))));
    if rows.is_empty() {
        chart = chart.child(div().py(px(20.)).text_center().text_color(Theme::text_placeholder()).child(crate::settings::label("没有可统计的记录")));
    }
    for (k, count, sum) in rows {
        let x = if measure.is_some() { sum } else { count as f64 };
        let pct = (x / max).clamp(0.02, 1.) as f32;
        let shown = if let Some(m) = measure { field::format_number(sum, m) } else { count.to_string() };
        chart = chart.child(div().id(SharedString::from(format!("tb-dash-row-{k}"))).flex().items_center().gap(px(8.))
            .child(div().w(px(120.)).flex_none().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(text_xs())).text_color(Theme::text_caption()).child(k))
            .child(div().flex_1().min_w_0().h(px(16.)).rounded(px(4.)).bg(Theme::fill_hover()).child(div().h_full().w(relative(pct)).rounded(px(4.)).bg(crate::theme::Theme::primary())))
            .child(div().w(px(88.)).flex_none().text_right().text_size(px(text_xs())).child(shown)));
    }
    div().size_full().flex().flex_col().gap(px(12.)).p(px(14.)).child(cards).child(chart).into_any_element()
}
