use chrono::{Datelike, NaiveDate};

#[derive(Debug, Clone)]
pub struct Birthday {
    pub id: u64,
    pub name: String,
    pub date: NaiveDate,
}

impl Birthday {
    pub fn formatted_date(&self) -> String {
        self.date.format("%Y-%m-%d").to_string()
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub birthday: Birthday,
    pub left: Option<Box<Node>>,
    pub right: Option<Box<Node>>,
}

impl Node {
    pub fn new(birthday: Birthday) -> Self {
        Self {
            birthday,
            left: None,
            right: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateField {
    Year,
    Month,
    Day,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
}

/// One year/month/day comparison made while walking past a node.
#[derive(Debug, Clone, Copy)]
pub struct FieldComparison {
    pub field: DateField,
    pub new_value: i32,
    pub current_value: i32,
    pub equal: bool,
}

/// A single node visited while searching for where a birthday belongs.
#[derive(Debug, Clone)]
pub struct VisitStep {
    pub node_id: u64,
    pub node_name: String,
    pub node_date: NaiveDate,
    pub comparisons: Vec<FieldComparison>,
    pub direction: Direction,
}

#[derive(Debug)]
pub enum InsertResult {
    Root,
    LeftLeaf {
        parent_name: String,
        trace: Vec<VisitStep>,
    },
    RightLeaf {
        parent_name: String,
        trace: Vec<VisitStep>,
    },
    DuplicateDate {
        existing_name: String,
    },
}

#[derive(Debug, Default)]
pub struct BirthdayTree {
    root: Option<Box<Node>>,
    next_id: u64,
    insertion_order: Vec<Birthday>,
}

impl BirthdayTree {
    pub fn new() -> Self {
        Self {
            root: None,
            next_id: 1,
            insertion_order: Vec::new(),
        }
    }

    pub fn root(&self) -> Option<&Node> {
        self.root.as_deref()
    }

    pub fn birthdays(&self) -> &[Birthday] {
        &self.insertion_order
    }

    pub fn len(&self) -> usize {
        self.insertion_order.len()
    }

    pub fn height(&self) -> usize {
        Self::node_height(self.root.as_deref())
    }

    pub fn clear(&mut self) {
        self.root = None;
        self.next_id = 1;
        self.insertion_order.clear();
    }

    pub fn insert(&mut self, name: String, date: NaiveDate) -> InsertResult {
        let birthday = Birthday {
            id: self.next_id,
            name,
            date,
        };

        if self.root.is_none() {
            self.next_id += 1;
            self.insertion_order.push(birthday.clone());
            self.root = Some(Box::new(Node::new(birthday)));

            return InsertResult::Root;
        }

        let result = Self::insert_into_node(
            self.root.as_deref_mut().expect("root was checked above"),
            birthday.clone(),
        );

        if !matches!(result, InsertResult::DuplicateDate { .. }) {
            self.next_id += 1;
            self.insertion_order.push(birthday);
        }

        result
    }

    fn insert_into_node(root: &mut Node, birthday: Birthday) -> InsertResult {
        let mut current = root;
        let mut trace = Vec::new();

        loop {
            if birthday.date == current.birthday.date {
                return InsertResult::DuplicateDate {
                    existing_name: current.birthday.name.clone(),
                };
            }

            let (comparisons, direction) =
                Self::compare_stepwise(birthday.date, current.birthday.date);

            trace.push(VisitStep {
                node_id: current.birthday.id,
                node_name: current.birthday.name.clone(),
                node_date: current.birthday.date,
                comparisons,
                direction,
            });

            match direction {
                /*
                 * A later date means the person is younger.
                 * Younger birthdays go to the LEFT.
                 */
                Direction::Left => {
                    if current.left.is_none() {
                        let parent_name = current.birthday.name.clone();
                        current.left = Some(Box::new(Node::new(birthday)));

                        return InsertResult::LeftLeaf { parent_name, trace };
                    }

                    current = current.left.as_deref_mut().expect("left node was checked");
                }

                /*
                 * An earlier date means the person is older.
                 * Older birthdays go to the RIGHT.
                 */
                Direction::Right => {
                    if current.right.is_none() {
                        let parent_name = current.birthday.name.clone();
                        current.right = Some(Box::new(Node::new(birthday)));

                        return InsertResult::RightLeaf { parent_name, trace };
                    }

                    current = current
                        .right
                        .as_deref_mut()
                        .expect("right node was checked");
                }
            }
        }
    }

    /// Compares two dates field by field (year, then month, then day),
    /// stopping at the first field that differs. `new_date` and
    /// `current_date` are assumed to be unequal.
    fn compare_stepwise(new_date: NaiveDate, current_date: NaiveDate) -> (Vec<FieldComparison>, Direction) {
        let mut comparisons = Vec::with_capacity(3);

        let year_equal = new_date.year() == current_date.year();

        comparisons.push(FieldComparison {
            field: DateField::Year,
            new_value: new_date.year(),
            current_value: current_date.year(),
            equal: year_equal,
        });

        if !year_equal {
            let direction = Self::direction_for(new_date.year(), current_date.year());

            return (comparisons, direction);
        }

        let month_equal = new_date.month() == current_date.month();

        comparisons.push(FieldComparison {
            field: DateField::Month,
            new_value: new_date.month() as i32,
            current_value: current_date.month() as i32,
            equal: month_equal,
        });

        if !month_equal {
            let direction = Self::direction_for(new_date.month() as i32, current_date.month() as i32);

            return (comparisons, direction);
        }

        /*
         * Year and month are equal, so the day must differ
         * (equal dates are already handled as duplicates above).
         */
        comparisons.push(FieldComparison {
            field: DateField::Day,
            new_value: new_date.day() as i32,
            current_value: current_date.day() as i32,
            equal: false,
        });

        let direction = Self::direction_for(new_date.day() as i32, current_date.day() as i32);

        (comparisons, direction)
    }

    fn direction_for(new_value: i32, current_value: i32) -> Direction {
        if new_value > current_value {
            Direction::Left
        } else {
            Direction::Right
        }
    }

    pub fn rebalance(&mut self) -> Option<Birthday> {
        self.root.as_ref()?;

        /*
         * Because younger nodes are on the left and older nodes are on
         * the right, this traversal produces:
         *
         * youngest -> oldest
         */
        let mut sorted_birthdays = Vec::new();

        Self::collect_youngest_to_oldest(self.root.as_deref(), &mut sorted_birthdays);

        self.root = Self::build_balanced_tree(&sorted_birthdays);

        self.root.as_deref().map(|node| node.birthday.clone())
    }

    fn collect_youngest_to_oldest(node: Option<&Node>, output: &mut Vec<Birthday>) {
        let Some(node) = node else {
            return;
        };

        Self::collect_youngest_to_oldest(node.left.as_deref(), output);

        output.push(node.birthday.clone());

        Self::collect_youngest_to_oldest(node.right.as_deref(), output);
    }

    fn build_balanced_tree(birthdays: &[Birthday]) -> Option<Box<Node>> {
        if birthdays.is_empty() {
            return None;
        }

        let middle = birthdays.len() / 2;

        Some(Box::new(Node {
            birthday: birthdays[middle].clone(),
            left: Self::build_balanced_tree(&birthdays[..middle]),
            right: Self::build_balanced_tree(&birthdays[middle + 1..]),
        }))
    }

    fn node_height(node: Option<&Node>) -> usize {
        let Some(node) = node else {
            return 0;
        };

        let left_height = Self::node_height(node.left.as_deref());

        let right_height = Self::node_height(node.right.as_deref());

        1 + left_height.max(right_height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("test date should be valid")
    }

    #[test]
    fn younger_birthday_goes_left() {
        let mut tree = BirthdayTree::new();

        tree.insert("Middle".to_string(), date(1995, 1, 1));

        let result = tree.insert("Younger".to_string(), date(2000, 1, 1));

        assert!(matches!(result, InsertResult::LeftLeaf { .. }));

        let root = tree.root().unwrap();

        assert_eq!(root.left.as_ref().unwrap().birthday.name, "Younger");
    }

    #[test]
    fn older_birthday_goes_right() {
        let mut tree = BirthdayTree::new();

        tree.insert("Middle".to_string(), date(1995, 1, 1));

        let result = tree.insert("Older".to_string(), date(1980, 1, 1));

        assert!(matches!(result, InsertResult::RightLeaf { .. }));

        let root = tree.root().unwrap();

        assert_eq!(root.right.as_ref().unwrap().birthday.name, "Older");
    }

    #[test]
    fn rebalance_reduces_tree_height() {
        let mut tree = BirthdayTree::new();

        for year in 1990..=1998 {
            tree.insert(year.to_string(), date(year, 1, 1));
        }

        let original_height = tree.height();

        tree.rebalance();

        assert!(tree.height() < original_height);
    }
}
