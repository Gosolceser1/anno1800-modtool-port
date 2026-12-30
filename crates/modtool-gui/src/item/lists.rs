//! The eight lists of the Item editor. While an item is open the lists hold
//! the data, like in the original; [`read`] takes the rows over.

use modtool_features::editors_objects::{
    AdditionalOutput, CraftableCost, GoodConsumption, InputBenefit, ItemModel, OriginRow,
    PassiveTradeGen, ReplaceInput, RewardPoolItem,
};

use crate::native::NativeForm;

fn text(value: &Option<String>) -> String {
    value.as_deref().unwrap_or("").trim().to_owned()
}

fn value(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Merge the rows of a list into the entries the object had. The lists are
/// sorted by name, so entries that are still there keep their old order and
/// the values the list does not show; `row` is what the list shows of one.
fn merge<T>(
    old: Vec<T>,
    mut rows: Vec<Vec<String>>,
    row: impl Fn(&T) -> Vec<String>,
    new: impl Fn(&[String]) -> T,
) -> Vec<T> {
    let mut merged = Vec::with_capacity(rows.len());
    for entry in old {
        let shown = row(&entry);
        if let Some(index) = rows.iter().position(|cells| *cells == shown) {
            rows.remove(index);
            merged.push(entry);
        }
    }
    merged.extend(rows.iter().map(|cells| new(cells)));
    merged
}

fn replace_row(entry: &ReplaceInput) -> Vec<String> {
    vec![text(&entry.old_input), text(&entry.new_input)]
}

fn output_row(entry: &AdditionalOutput) -> Vec<String> {
    let (amount, cycle) = (text(&entry.amount), text(&entry.additional_output_cycle));
    vec![format!("{amount}/{cycle}"), text(&entry.product)]
}

fn origin_row(entry: &OriginRow) -> Vec<String> {
    vec![entry.list_type.trim().to_owned(), text(&entry.weight)]
}

fn need_row(entry: &GoodConsumption) -> Vec<String> {
    vec![
        format!("{} %", text(&entry.amount_in_percent)),
        text(&entry.provided_need),
    ]
}

fn craft_row(entry: &CraftableCost) -> Vec<String> {
    vec![text(&entry.amount), text(&entry.product)]
}

fn benefit_row(entry: &InputBenefit) -> Vec<String> {
    vec![text(&entry.product)]
}

/// Fill all lists.
pub(crate) fn show(form: &NativeForm, model: &ItemModel, name_of: &dyn Fn(&str) -> String) {
    let fill = |list: &str, rows: Vec<Vec<String>>| {
        form.listview_clear(list);
        for row in rows {
            form.listview_add_row(list, &row);
        }
    };
    // The GUID is the last cell and gives the name in the first one.
    let named = |mut cells: Vec<String>| {
        let name = name_of(cells.last().map_or("", String::as_str));
        cells.insert(0, name);
        cells
    };
    let replace = model.factory.replace_inputs.iter().map(|entry| {
        let mut cells = replace_row(entry);
        cells.insert(0, name_of(&cells[1]));
        cells.insert(0, name_of(&cells[1]));
        cells
    });
    fill("$LREPLACE", replace.collect());
    let outputs = model.factory.additional_outputs.iter();
    let outputs = outputs.filter(|entry| !entry.is_boost());
    fill(
        "$LGUILDHOUSEACTIONS",
        outputs.map(|entry| named(output_row(entry))).collect(),
    );
    let targets = model.item_effect.targets.iter();
    fill(
        "$LTARGETLIST",
        targets.map(|guid| named(vec![guid.clone()])).collect(),
    );
    let origins = model.origins.iter().map(|entry| {
        let mut cells = origin_row(entry);
        let name = entry.name.clone();
        cells.insert(0, name.unwrap_or_else(|| name_of(&entry.list_type)));
        cells
    });
    fill("$LORIGINSLIST", origins.collect());
    let needs = model.residence.good_consumptions.iter();
    fill(
        "$LNEEDBONUS",
        needs.map(|entry| named(need_row(entry))).collect(),
    );
    let costs = model.crafting_costs.iter();
    fill(
        "$LCRAFTITEMS",
        costs.map(|entry| named(craft_row(entry))).collect(),
    );
    let goods = model.passive_trade.iter().flat_map(|pool| &pool.pool_items);
    fill(
        "$LPASSIVELIST",
        goods
            .map(|item| named(vec![text(&item.item_link)]))
            .collect(),
    );
    let benefits = model.population.input_benefits.iter();
    fill(
        "$LRESIDENTBONUS",
        benefits
            .map(|entry| named(vec![" ".to_owned(), text(&entry.product)]))
            .collect(),
    );
}

/// Take the rows of all lists over. `benefit` has the values that new goods in
/// `$LRESIDENTBONUS` get.
pub(crate) fn read(form: &NativeForm, model: &mut ItemModel, benefit: &InputBenefit) {
    let rows = |list: &str, columns: &[usize]| -> Vec<Vec<String>> {
        (0..form.listview_count(list))
            .map(|row| {
                columns
                    .iter()
                    .map(|column| form.listview_cell(list, row, *column).trim().to_owned())
                    .collect()
            })
            .collect()
    };
    let factory = &mut model.factory;
    factory.replace_inputs = merge(
        std::mem::take(&mut factory.replace_inputs),
        rows("$LREPLACE", &[2, 3]),
        replace_row,
        |cells| ReplaceInput {
            old_input: value(&cells[0]),
            new_input: value(&cells[1]),
        },
    );
    // The own product ("boost") has its own fields and is not in the list.
    let (boost, outputs): (Vec<_>, Vec<_>) = std::mem::take(&mut factory.additional_outputs)
        .into_iter()
        .partition(AdditionalOutput::is_boost);
    factory.additional_outputs = merge(
        outputs,
        rows("$LGUILDHOUSEACTIONS", &[1, 2]),
        output_row,
        |cells| {
            let (amount, cycle) = cells[0].split_once('/').unwrap_or((&cells[0], ""));
            AdditionalOutput {
                product: value(&cells[1]),
                amount: value(amount),
                additional_output_cycle: value(cycle),
                ..Default::default()
            }
        },
    );
    factory.additional_outputs.extend(boost);
    model.item_effect.targets = merge(
        std::mem::take(&mut model.item_effect.targets),
        rows("$LTARGETLIST", &[1]),
        |guid| vec![guid.trim().to_owned()],
        |cells| cells[0].clone(),
    );
    let names = rows("$LORIGINSLIST", &[0, 1]);
    model.origins = merge(
        std::mem::take(&mut model.origins),
        rows("$LORIGINSLIST", &[1, 2]),
        origin_row,
        |cells| OriginRow {
            name: names
                .iter()
                .find(|row| row[1] == cells[0])
                .map(|row| row[0].clone()),
            list_type: cells[0].clone(),
            weight: value(&cells[1]),
        },
    );
    model.residence.good_consumptions = merge(
        std::mem::take(&mut model.residence.good_consumptions),
        rows("$LNEEDBONUS", &[1, 2]),
        // "%" alone: the cell was trimmed, too.
        |entry| {
            let mut cells = need_row(entry);
            cells[0] = cells[0].trim().to_owned();
            cells
        },
        |cells| {
            let percent = cells[0].trim_end_matches('%').trim();
            GoodConsumption {
                provided_need: value(&cells[1]),
                amount_in_percent: Some(if percent.is_empty() { "0" } else { percent }.to_owned()),
            }
        },
    );
    model.crafting_costs = merge(
        std::mem::take(&mut model.crafting_costs),
        rows("$LCRAFTITEMS", &[1, 2]),
        craft_row,
        |cells| CraftableCost {
            product: value(&cells[1]),
            amount: value(&cells[0]),
        },
    );
    model.population.input_benefits = merge(
        std::mem::take(&mut model.population.input_benefits),
        rows("$LRESIDENTBONUS", &[2]),
        benefit_row,
        |cells| InputBenefit {
            product: value(&cells[0]),
            ..benefit.clone()
        },
    );
    let goods: Vec<String> = rows("$LPASSIVELIST", &[1]).into_iter().flatten().collect();
    set_passive_goods(model, &goods);
}

/// The goods of the harbour activity. Another selection gets amounts and
/// chances of its own when it is saved (57069).
pub(crate) fn set_passive_goods(model: &mut ItemModel, goods: &[String]) {
    let sorted = |mut goods: Vec<String>| {
        goods.sort();
        goods
    };
    let old = model.passive_trade.iter().flat_map(|pool| &pool.pool_items);
    let old = sorted(old.map(|item| text(&item.item_link)).collect());
    if old == sorted(goods.to_vec()) {
        return;
    }
    let pool = model
        .passive_trade
        .get_or_insert_with(PassiveTradeGen::default);
    pool.pool_items = goods
        .iter()
        .map(|guid| RewardPoolItem {
            item_link: value(guid),
            ..Default::default()
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_keep_order_and_hidden_values() {
        let good = |product: &str, supply: &str| InputBenefit {
            product: value(product),
            additional_supply: value(supply),
            ..Default::default()
        };
        // The list shows the goods sorted by name; "2" was deleted, "4" added.
        let rows = ["1", "3", "4"].map(|guid| vec![guid.to_owned()]);
        let merged = merge(
            vec![good("3", "30"), good("2", "20"), good("1", "10")],
            rows.to_vec(),
            benefit_row,
            |cells| good(&cells[0], "5"),
        );
        assert_eq!(merged, [good("3", "30"), good("1", "10"), good("4", "5")]);
    }

    #[test]
    fn unchanged_goods_keep_their_pool() {
        let item = |guid: &str| RewardPoolItem {
            item_link: value(guid),
            weight: value("7"),
            ..Default::default()
        };
        let mut model = ItemModel {
            passive_trade: Some(PassiveTradeGen {
                pool_items: vec![item("2"), item("1")],
                ..Default::default()
            }),
            ..Default::default()
        };
        set_passive_goods(&mut model, &["1".into(), "2".into()]);
        assert_eq!(
            model.passive_trade.as_ref().unwrap().pool_items,
            [item("2"), item("1")]
        );
        set_passive_goods(&mut model, &["1".into()]);
        let items = &model.passive_trade.as_ref().unwrap().pool_items;
        assert_eq!((items.len(), &items[0].weight), (1, &None));
        let mut empty = ItemModel::default();
        set_passive_goods(&mut empty, &[]);
        assert!(empty.passive_trade.is_none());
    }
}
