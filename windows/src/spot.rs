//! The parts of a window that react: for the pointer, the keyboard and screen readers.

use crate::gfx::Rect;
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::Adapter;
use std::hash::{DefaultHasher, Hash, Hasher};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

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

/// Sent to the window when a screen reader presses something. The first value is the spot's number,
/// the second is 0 to press it, or 1 or -1 to move a slider.
pub const WM_PRESSED: u32 = WM_APP + 20;

/// Tells screen readers what's in a window. Costs nothing while none is running.
pub struct Reader {
    adapter: Adapter,
    title: &'static str,
}

struct Forward(isize);

impl ActionHandler for Forward {
    // Can be called on another thread.
    fn do_action(&mut self, request: ActionRequest) {
        let how = match request.action {
            Action::Click => 0,
            Action::Increment => 1,
            Action::Decrement => -1,
            _ => return,
        };
        let _ = unsafe { PostMessageW(Some(HWND(self.0 as *mut _)), WM_PRESSED, WPARAM(request.target_node.0 as usize), LPARAM(how)) };
    }
}

struct FirstTree(Option<TreeUpdate>);

impl ActivationHandler for FirstTree {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.take()
    }
}

const ROOT: NodeId = NodeId(1);

pub fn number(hit: &Hit) -> u64 {
    let mut hasher = DefaultHasher::new();
    hit.hash(&mut hasher);
    hasher.finish() | 2 // Never the same as the window.
}

impl Reader {
    pub fn new(window: HWND, title: &'static str) -> Self {
        Self { adapter: Adapter::new(accesskit_windows::HWND(window.0 as _), false, Forward(window.0 as isize)), title }
    }

    /// Answers WM_GETOBJECT.
    pub fn answer(&mut self, w: WPARAM, l: LPARAM, spots: &[Spot], focus: Option<&Hit>, scale: f32) -> Option<LRESULT> {
        let mut tree = FirstTree(Some(tree(self.title, spots, focus, scale)));
        let result = self.adapter.handle_wm_getobject(accesskit_windows::WPARAM(w.0), accesskit_windows::LPARAM(l.0), &mut tree)?;
        let result: accesskit_windows::LRESULT = result.into();
        Some(LRESULT(result.0))
    }

    pub fn update(&mut self, spots: &[Spot], focus: Option<&Hit>, scale: f32) {
        let title = self.title;
        if let Some(events) = self.adapter.update_if_active(|| tree(title, spots, focus, scale)) {
            events.raise();
        }
    }

    pub fn set_active(&mut self, active: bool) {
        if let Some(events) = self.adapter.update_window_focus_state(active) {
            events.raise();
        }
    }
}

fn tree(title: &str, spots: &[Spot], focus: Option<&Hit>, scale: f32) -> TreeUpdate {
    let mut nodes: Vec<(NodeId, Node)> = vec![];
    for spot in spots {
        let id = NodeId(number(&spot.hit));
        if nodes.iter().any(|(other, _)| *other == id) {
            continue;
        }
        let mut node = Node::new(match spot.state {
            State::Button => Role::Button,
            State::Switch(_) => Role::Switch,
            State::Choice(_) => Role::RadioButton,
            State::Slider { .. } => Role::Slider,
            State::Text => Role::Label,
        });
        match spot.state {
            State::Switch(on) | State::Choice(on) => node.set_toggled(if on { Toggled::True } else { Toggled::False }),
            State::Slider { value, min, max, step } => {
                node.set_numeric_value(value);
                node.set_min_numeric_value(min);
                node.set_max_numeric_value(max);
                node.set_numeric_value_step(step);
                node.add_action(Action::Increment);
                node.add_action(Action::Decrement);
            }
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
