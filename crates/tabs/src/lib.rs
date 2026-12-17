//! Порядок табов и выбор активной сессии одного окна.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    AfterActive,
    End,
}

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
    pub fn open(&mut self, value: T, placement: Placement) -> Id {
        let id = Id(self.next);
        self.next += 1;
        let position = match placement {
            Placement::End => self.items.len(),
            Placement::AfterActive => self
                .active
                .and_then(|active| self.index(active))
                .map_or(self.items.len(), |index| index + 1),
        };
        self.items.insert(position, (id, value));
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
#[path = "lib_tests.rs"]
mod tests;
