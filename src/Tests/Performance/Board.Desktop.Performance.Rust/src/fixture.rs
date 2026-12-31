//! Same IDs, titles, order and per-product revisions as Board.Desktop.Performance/Fixture.cs.
use board_composition::{
    product_backlog::{self as backlog, Create, Operation, Plan},
    product_registry::{Action, Change, Product, Request},
};
use board_desktop::workspace::Workspace;
use uuid::Uuid;

pub const PRODUCTS: i32 = 12;
pub const CARDS: i32 = 8;

#[derive(Clone, Copy)]
pub struct Size {
    pub products: i32,
    pub cards: i32,
}
pub const STANDARD: Size = Size {
    products: PRODUCTS,
    cards: CARDS,
};
pub const LARGE: Size = Size {
    products: 2,
    cards: 1000,
};

pub fn id(number: i32) -> Uuid {
    Uuid::from_u128(((number as u128) << 96) | 1)
}
pub fn name(product: i32) -> String {
    format!("診所 {product:02}")
}
pub fn title(product: i32, card: i32) -> String {
    format!("時段 {product:02}-{card:02}")
}

fn key(product: i32, card: i32, cards: i32) -> i32 {
    cards.max(100) * product + card
}

pub fn seed(work: &Workspace, size: Size) {
    for product in 1..=size.products {
        let product_id = id(product);
        let receipt = work
            .change(&Change {
                product_id,
                action: Action::Create,
                request: Request {
                    operation_id: id(2000 + product),
                    expected_revision: 0,
                    name: name(product),
                },
            })
            .unwrap();
        assert!(receipt.accepted);
        check_product(product, &receipt.product.unwrap());
        for index in 1..=size.cards {
            let op = Operation {
                product_id,
                operation_id: id(3000 + key(product, index, size.cards)),
                actor: "local-owner".into(),
                request: backlog::Request {
                    expected_revision: index - 1,
                    change: backlog::Change::Create(Create {
                        item_id: id(key(product, index, size.cards)),
                        kind: "Epic".into(),
                        title: title(product, index),
                        ..Default::default()
                    }),
                },
            };
            let receipt = work.submit_plan(&op).unwrap();
            assert!(receipt.accepted && receipt.revision == index);
            work.confirm_plan(&op, &receipt).unwrap();
        }
    }
    check_directory(&work.products().unwrap(), size.products);
    for number in 1..=size.products {
        check_snapshot(number, read(work, number), size.cards);
    }
}

pub fn read(work: &Workspace, number: i32) -> (Product, Plan) {
    (
        work.product(id(number)).unwrap(),
        work.plan(id(number)).unwrap(),
    )
}

fn check_product(number: i32, product: &Product) {
    assert_eq!(product.id, id(number));
    assert_eq!(product.name, name(number));
    assert_eq!(product.revision, 1);
}

pub fn check_directory(products: &[Product], count: i32) {
    assert_eq!(products.len(), count as usize);
    for (row, product) in products.iter().enumerate() {
        check_product(row as i32 + 1, product);
    }
}

pub fn check_snapshot(number: i32, (product, plan): (Product, Plan), cards: i32) {
    check_product(number, &product);
    assert_eq!(plan.backlog.revision, cards);
    assert_eq!(plan.calendar.calendar_revision, 0);
    assert_eq!(plan.backlog.items.len(), cards as usize);
    for (row, item) in plan.backlog.items.iter().enumerate() {
        let card = row as i32 + 1;
        assert_eq!(item.id, id(key(number, card, cards)));
        assert_eq!(item.title, title(number, card));
    }
}
