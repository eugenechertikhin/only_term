//! Порядок табов и выбор активной сессии одного окна.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id(u64);

pub struct Tabs<T> {
    items: Vec<(Id, T)>,
    active: Option<Id>,
    next: u64,
}

impl<T> Default for Tabs<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            active: None,
            next: 0,
        }
    }
}

impl<T> Tabs<T> {
    pub fn open(&mut self, value: T) -> Id {
        let id = Id(self.next);
        self.next += 1;
        self.items.push((id, value));
        self.active = Some(id);
        id
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id, &T)> {
        self.items.iter().map(|(id, t)| (*id, t))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Id, &mut T)> {
        self.items.iter_mut().map(|(id, t)| (*id, t))
    }

    pub fn active(&self) -> Option<Id> {
        self.active
    }

    pub fn current_mut(&mut self) -> Option<&mut T> {
        let id = self.active?;
        self.items
            .iter_mut()
            .find(|item| item.0 == id)
            .map(|item| &mut item.1)
    }

    fn index(&self, id: Id) -> Option<usize> {
        self.items.iter().position(|item| item.0 == id)
    }

    pub fn select(&mut self, id: Id) {
        if self.index(id).is_some() {
            self.active = Some(id);
        }
    }

    pub fn select_index(&mut self, index: usize) {
        if let Some((id, _)) = self.items.get(index) {
            self.active = Some(*id);
        }
    }

    pub fn cycle(&mut self, backwards: bool) {
        if let Some(index) = self.active.and_then(|id| self.index(id)) {
            let len = self.items.len();
            self.select_index((index + if backwards { len - 1 } else { 1 }) % len);
        }
    }

    pub fn move_to(&mut self, id: Id, target: Id) {
        if let (Some(from), Some(to)) = (self.index(id), self.index(target)) {
            let item = self.items.remove(from);
            self.items.insert(to, item);
        }
    }

    pub fn close(&mut self, id: Id) -> Option<T> {
        let index = self.index(id)?;
        let (_, item) = self.items.remove(index);
        if self.active == Some(id) {
            self.active = self
                .items
                .get(index)
                .or_else(|| self.items.last())
                .map(|item| item.0);
        }
        Some(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_ids_and_neighbor_after_close() {
        let mut tabs = Tabs::default();
        let a = tabs.open("a");
        let b = tabs.open("b");
        let c = tabs.open("c");
        tabs.move_to(c, a);
        assert_eq!(tabs.active(), Some(c));
        assert_eq!(tabs.close(b), Some("b"));
        assert_eq!(tabs.active(), Some(c));
        tabs.close(c);
        assert_eq!(tabs.active(), Some(a));
        tabs.close(a);
        assert_eq!(tabs.active(), None);
        assert_ne!(tabs.open("d"), a);
    }
    #[test]
    fn numbered_tabs_and_wrap() {
        let mut tabs = Tabs::default();
        for i in 1..=10 {
            tabs.open(i);
        }
        tabs.cycle(false);
        assert_eq!(tabs.current_mut(), Some(&mut 1));
        tabs.cycle(true);
        tabs.select_index(99);
        assert_eq!(tabs.current_mut(), Some(&mut 10));
        tabs.select_index(0);
        tabs.select_index(9);
        assert_eq!(tabs.current_mut(), Some(&mut 10));
    }
}
