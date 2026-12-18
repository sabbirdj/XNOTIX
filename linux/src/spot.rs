//! The parts of a window that react: for the pointer, the keyboard and screen readers.

use crate::gfx::Rect;
use crate::sys::{self, Area, Message, Window};
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use accesskit_unix::Adapter;
use std::hash::{DefaultHasher, Hash, Hasher};

/// What a spot is for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Hit {
    // The list
    Card(String),
    CardClear(String),
    CardCode(String),
    CallDecline(String),
    CallSilence(String),
    ShowLess(String),
    ThreadClear(String),
    SwipeClear,

    // The buttons above an open stack
    Fold,
    ClearAll,
    Menu,

    // The other cards in the widget
    Pair,
    GetApp,
    HaveApp,
    OpenAppPage,
    NewCode,
    PairingDone,

    // The control center
    Page(usize),
    /// Which setting, and which part of it.
    Row(usize, usize),

    /// Only text.
    Info(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Button,
    Switch(bool),
    /// One of several choices.
    Choice(bool),
    Slider { value: f64, min: f64, max: f64, step: f64 },
    /// What's written in it.
    Field(String),
    Text,
}

#[derive(Clone, Debug)]
pub struct Spot {
    pub hit: Hit,
    pub rect: Rect,
    pub name: String,
    pub state: State,
}

impl Hit {
    /// The card that it belongs to.
    pub fn card(&self) -> Option<&String> {
        match self {
            Hit::Card(key) | Hit::CardClear(key) | Hit::CardCode(key) | Hit::CallDecline(key) | Hit::CallSilence(key) => Some(key),
            _ => None,
        }
    }
}

impl Spot {
    pub fn button(hit: Hit, rect: Rect, name: impl Into<String>) -> Self {
        Self { hit, rect, name: name.into(), state: State::Button }
    }

    pub fn is_active(&self) -> bool {
        self.state != State::Text
    }
}

/// The topmost one at this place. Later spots are on top of earlier ones.
pub fn at(spots: &[Spot], x: f32, y: f32) -> Option<&Spot> {
    spots.iter().rev().find(|s| s.is_active() && s.rect.contains(x, y))
}

/// The next one for the Tab key.
pub fn next(spots: &[Spot], from: Option<&Hit>, backwards: bool) -> Option<Hit> {
    let active: Vec<&Spot> = spots.iter().filter(|s| s.is_active()).collect();
    let count = active.len();
    let now = from.and_then(|hit| active.iter().position(|s| s.hit == *hit));
    let index = match (now, backwards) {
        (_, _) if count == 0 => return None,
        (None, false) => 0,
        (None, true) => count - 1,
        (Some(i), false) => (i + 1) % count,
        (Some(i), true) => (i + count - 1) % count,
    };
    Some(active[index].hit.clone())
}

/// Tells screen readers what's in a window. Costs nothing while none is running.
pub struct Reader {
    adapter: Adapter,
    title: &'static str,
    place: Area,
}

/// All of these are called on another thread.
struct Forward(Window);

impl ActionHandler for Forward {
    fn do_action(&mut self, request: ActionRequest) {
        let how = match request.action {
            Action::Click => 0,
            Action::Increment => 1,
            Action::Decrement => -1,
            _ => return,
        };
        sys::send(Message::Pressed { window: self.0, number: request.target_node.0, how });
    }
}

impl ActivationHandler for Forward {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        // It comes with the next picture.
        sys::send(Message::ReaderStarted);
        None
    }
}

impl DeactivationHandler for Forward {
    fn deactivate_accessibility(&mut self) {}
}

const ROOT: NodeId = NodeId(1);

pub fn number(hit: &Hit) -> u64 {
    let mut hasher = DefaultHasher::new();
    hit.hash(&mut hasher);
    hasher.finish() | 2 // Never the same as the window.
}

impl Reader {
    pub fn new(window: Window, title: &'static str) -> Self {
        Self { adapter: Adapter::new(Forward(window), Forward(window), Forward(window)), title, place: Area::default() }
    }

    pub fn update(&mut self, spots: &[Spot], focus: Option<&Hit>, scale: f32, place: Area) {
        if self.place != place {
            self.place = place;
            let bounds = accesskit::Rect { x0: place.left as f64, y0: place.top as f64, x1: place.right as f64, y1: place.bottom as f64 };
            self.adapter.set_root_window_bounds(bounds, bounds);
        }
        let title = self.title;
        self.adapter.update_if_active(|| tree(title, spots, focus, scale));
    }

    pub fn set_active(&mut self, active: bool) {
        self.adapter.update_window_focus_state(active);
    }
}

fn tree(title: &str, spots: &[Spot], focus: Option<&Hit>, scale: f32) -> TreeUpdate {
    let mut nodes: Vec<(NodeId, Node)> = vec![];
    for spot in spots {
        let id = NodeId(number(&spot.hit));
        if nodes.iter().any(|(other, _)| *other == id) {
            continue;
        }
        let mut node = Node::new(match &spot.state {
            State::Button => Role::Button,
            State::Switch(_) => Role::Switch,
            State::Choice(_) => Role::RadioButton,
            State::Slider { .. } => Role::Slider,
            State::Field(_) => Role::TextInput,
            State::Text => Role::Label,
        });
        match &spot.state {
            State::Switch(on) | State::Choice(on) => node.set_toggled(if *on { Toggled::True } else { Toggled::False }),
            State::Slider { value, min, max, step } => {
                node.set_numeric_value(*value);
                node.set_min_numeric_value(*min);
                node.set_max_numeric_value(*max);
                node.set_numeric_value_step(*step);
                node.add_action(Action::Increment);
                node.add_action(Action::Decrement);
            }
            State::Field(content) => node.set_value(content.as_str()),
            _ => {}
        }
        if spot.state == State::Text {
            node.set_value(spot.name.as_str());
        } else {
            node.set_label(spot.name.as_str());
            node.add_action(Action::Focus);
            node.add_action(Action::Click);
        }
        let (s, r) = (scale as f64, spot.rect);
        node.set_bounds(accesskit::Rect { x0: r.x as f64 * s, y0: r.y as f64 * s, x1: r.right() as f64 * s, y1: r.bottom() as f64 * s });
        nodes.push((id, node));
    }
    let mut root = Node::new(Role::Window);
    root.set_label(title);
    root.set_children(nodes.iter().map(|(id, _)| *id).collect::<Vec<_>>());
    let focus = focus.map(|hit| NodeId(number(hit))).filter(|id| nodes.iter().any(|(other, _)| other == id)).unwrap_or(ROOT);
    nodes.push((ROOT, root));
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
}
