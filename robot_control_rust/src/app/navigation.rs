//! Navigation model: the single source of truth for the application's tabs.
//!
//! Each [`TabMeta`] row binds a tab variant to its bilingual label, icon, view
//! function, and whether the shell wraps the view in the outer document
//! `ScrollArea`. Sidebar grouping is defined once in [`NAV_GROUPS`].
//!
//! Adding a page means adding one row to [`TAB_META`] and listing the tab in a
//! single [`NAV_GROUPS`] entry; the unit tests below reject duplicate, missing,
//! or ungrouped tabs.

use crate::i18n::{Language, Tr};
use crate::views::ui_kit::IconKind;

use super::AppState;

use crate::views;

// 导航标签

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Dashboard,
    Connections,
    SerialDebug,
    ProtocolAnalysis,
    PacketBuilder,
    Topology,
    PidControl,
    NnTuning,
    DataViz,
    SimulationLab,
    ModbusTools,
    CanopenTools,
}

/// Renders one view body into the given UI; the shell owns scrolling/scrollbars.
pub type ViewFn = fn(&mut egui::Ui, &mut AppState);

/// Authoritative metadata for one navigation tab.
#[derive(Clone, Copy)]
pub struct TabMeta {
    pub tab: ActiveTab,
    pub label: fn(Language) -> &'static str,
    pub icon: IconKind,
    pub view: ViewFn,
    /// `true` when the view is a resilient document/form that needs the outer
    /// document `ScrollArea`; `false` for fixed-height IDE viewports that
    /// scroll internally.
    pub outer_scroll: bool,
}

/// Every tab, in tab-strip and preference-index order.
///
/// This table is the authoritative navigation list: labels, icons, view
/// routing, and scroll behavior all come from here.
pub const TAB_META: [TabMeta; 12] = [
    TabMeta {
        tab: ActiveTab::Dashboard,
        label: Tr::tab_dashboard,
        icon: IconKind::Dashboard,
        view: views::dashboard::show,
        outer_scroll: true,
    },
    TabMeta {
        tab: ActiveTab::Connections,
        label: Tr::tab_connections,
        icon: IconKind::Connections,
        view: views::connections::show,
        outer_scroll: true,
    },
    TabMeta {
        tab: ActiveTab::SerialDebug,
        label: Tr::tab_terminal,
        icon: IconKind::Terminal,
        view: views::serial_debug::show,
        outer_scroll: false,
    },
    TabMeta {
        tab: ActiveTab::ProtocolAnalysis,
        label: Tr::tab_protocol_analysis,
        icon: IconKind::Packet,
        view: views::protocol_analysis::show,
        outer_scroll: false,
    },
    TabMeta {
        tab: ActiveTab::PacketBuilder,
        label: Tr::tab_packet_builder,
        icon: IconKind::Packet,
        view: views::packet_builder::show,
        outer_scroll: false,
    },
    TabMeta {
        tab: ActiveTab::Topology,
        label: Tr::tab_topology,
        icon: IconKind::Topology,
        view: views::topology::show,
        outer_scroll: true,
    },
    TabMeta {
        tab: ActiveTab::PidControl,
        label: Tr::tab_pid_control,
        icon: IconKind::Pid,
        view: views::pid_control::show,
        outer_scroll: true,
    },
    TabMeta {
        tab: ActiveTab::NnTuning,
        label: Tr::tab_nn_tuning,
        icon: IconKind::Neural,
        view: views::nn_tuning::show,
        outer_scroll: true,
    },
    TabMeta {
        tab: ActiveTab::DataViz,
        label: Tr::tab_data_viz,
        icon: IconKind::Visualization,
        view: views::data_viz::show,
        outer_scroll: false,
    },
    TabMeta {
        tab: ActiveTab::SimulationLab,
        label: Tr::tab_simulation_lab,
        icon: IconKind::Simulation,
        view: views::simulation_lab::show,
        outer_scroll: false,
    },
    TabMeta {
        tab: ActiveTab::ModbusTools,
        label: Tr::tab_modbus,
        icon: IconKind::Modbus,
        view: views::modbus_view::show,
        outer_scroll: true,
    },
    TabMeta {
        tab: ActiveTab::CanopenTools,
        label: Tr::tab_canopen,
        icon: IconKind::Canopen,
        view: views::canopen_view::show,
        outer_scroll: true,
    },
];

/// Canonical tab order, derived from [`TAB_META`] so the two cannot diverge.
static ALL_TABS: [ActiveTab; TAB_META.len()] = {
    let mut tabs = [TAB_META[0].tab; TAB_META.len()];
    let mut index = 0;
    while index < TAB_META.len() {
        tabs[index] = TAB_META[index].tab;
        index += 1;
    }
    tabs
};

impl ActiveTab {
    /// Metadata row for this tab.
    pub fn meta(&self) -> &'static TabMeta {
        TAB_META
            .iter()
            .find(|meta| meta.tab == *self)
            .expect("every ActiveTab variant has exactly one TAB_META row")
    }

    pub fn label(&self, lang: Language) -> &'static str {
        (self.meta().label)(lang)
    }

    /// All tabs in canonical order.
    pub fn all() -> &'static [ActiveTab] {
        &ALL_TABS
    }

    pub fn icon_kind(&self) -> IconKind {
        self.meta().icon
    }

    /// Render this tab's view body, applying the outer document scroll behavior
    /// declared in the metadata table.
    pub fn render_view(&self, ui: &mut egui::Ui, state: &mut AppState) {
        let meta = self.meta();
        if meta.outer_scroll {
            egui::ScrollArea::vertical()
                .id_salt(("document_viewport_scroll", *self as usize))
                .auto_shrink([false, false])
                .show(ui, |ui| (meta.view)(ui, state));
        } else {
            (meta.view)(ui, state);
        }
    }
}

// 侧边栏分组

pub struct NavGroup {
    name_zh: &'static str,
    name_en: &'static str,
    tabs: &'static [ActiveTab],
}

impl NavGroup {
    pub fn label(&self, lang: Language) -> &'static str {
        match lang {
            Language::Chinese => self.name_zh,
            Language::English => self.name_en,
        }
    }

    pub fn tabs(&self) -> &'static [ActiveTab] {
        self.tabs
    }
}

pub const NAV_GROUPS: &[NavGroup] = &[
    NavGroup {
        name_zh: "基础与通信",
        name_en: "CORE & COMM",
        tabs: &[
            ActiveTab::Dashboard,
            ActiveTab::Connections,
            ActiveTab::SerialDebug,
        ],
    },
    NavGroup {
        name_zh: "协议与总线",
        name_en: "BUS & PROTOCOL",
        tabs: &[
            ActiveTab::ProtocolAnalysis,
            ActiveTab::PacketBuilder,
            ActiveTab::ModbusTools,
            ActiveTab::CanopenTools,
            ActiveTab::Topology,
        ],
    },
    NavGroup {
        name_zh: "控制与算法",
        name_en: "CONTROL & AI",
        tabs: &[
            ActiveTab::PidControl,
            ActiveTab::NnTuning,
            ActiveTab::DataViz,
            ActiveTab::SimulationLab,
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::{ActiveTab, Language, NAV_GROUPS, TAB_META};

    /// Explicit navigation spec: order is part of the public contract because
    /// `active_tab_idx` persists tab positions in preferences.
    const EXPECTED_TABS: [ActiveTab; 12] = [
        ActiveTab::Dashboard,
        ActiveTab::Connections,
        ActiveTab::SerialDebug,
        ActiveTab::ProtocolAnalysis,
        ActiveTab::PacketBuilder,
        ActiveTab::Topology,
        ActiveTab::PidControl,
        ActiveTab::NnTuning,
        ActiveTab::DataViz,
        ActiveTab::SimulationLab,
        ActiveTab::ModbusTools,
        ActiveTab::CanopenTools,
    ];

    /// Exhaustive variant-to-position spec. Adding an `ActiveTab` variant
    /// breaks compilation here until it is classified against
    /// [`EXPECTED_TABS`], so tests cannot silently pass while a variant has no
    /// `TAB_META` row.
    fn spec_position(tab: ActiveTab) -> usize {
        match tab {
            ActiveTab::Dashboard => 0,
            ActiveTab::Connections => 1,
            ActiveTab::SerialDebug => 2,
            ActiveTab::ProtocolAnalysis => 3,
            ActiveTab::PacketBuilder => 4,
            ActiveTab::Topology => 5,
            ActiveTab::PidControl => 6,
            ActiveTab::NnTuning => 7,
            ActiveTab::DataViz => 8,
            ActiveTab::SimulationLab => 9,
            ActiveTab::ModbusTools => 10,
            ActiveTab::CanopenTools => 11,
        }
    }

    #[test]
    fn enum_variants_match_navigation_spec() {
        for tab in EXPECTED_TABS {
            let position = spec_position(tab);
            assert!(
                position < EXPECTED_TABS.len(),
                "{tab:?} is classified past EXPECTED_TABS"
            );
            assert_eq!(
                EXPECTED_TABS[position], tab,
                "{tab:?} is classified at the wrong position"
            );
        }
    }

    #[test]
    fn table_has_every_tab_exactly_once_in_order() {
        assert_eq!(TAB_META.len(), EXPECTED_TABS.len());
        assert_eq!(ActiveTab::all(), EXPECTED_TABS.as_slice());

        for (index, tab) in EXPECTED_TABS.iter().enumerate() {
            assert_eq!(
                TAB_META[index].tab, *tab,
                "TAB_META row {index} must be {tab:?}"
            );
            let occurrences = TAB_META.iter().filter(|meta| meta.tab == *tab).count();
            assert_eq!(occurrences, 1, "{tab:?} must appear exactly once");
        }
    }

    #[test]
    fn every_tab_is_grouped_exactly_once() {
        assert!(!NAV_GROUPS.is_empty());

        let mut grouped = 0usize;
        for tab in EXPECTED_TABS {
            let occurrences = NAV_GROUPS
                .iter()
                .flat_map(|group| group.tabs().iter())
                .filter(|candidate| **candidate == tab)
                .count();
            assert_eq!(occurrences, 1, "{tab:?} must belong to exactly one group");
            grouped += occurrences;
        }
        assert_eq!(grouped, EXPECTED_TABS.len());

        for lang in [Language::English, Language::Chinese] {
            for (index, group) in NAV_GROUPS.iter().enumerate() {
                assert!(!group.tabs().is_empty(), "group {index} must not be empty");
                assert!(!group.label(lang).trim().is_empty());
                for other in &NAV_GROUPS[index + 1..] {
                    assert_ne!(group.label(lang), other.label(lang));
                }
            }
        }
    }

    #[test]
    fn labels_are_unique_per_language() {
        for lang in [Language::English, Language::Chinese] {
            for (index, tab) in EXPECTED_TABS.iter().enumerate() {
                let label = tab.label(lang);
                assert!(
                    !label.trim().is_empty(),
                    "{tab:?} has an empty {lang:?} label"
                );
                for other in &EXPECTED_TABS[index + 1..] {
                    assert_ne!(
                        label,
                        other.label(lang),
                        "{tab:?} and {other:?} share the {lang:?} label {label:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn each_tab_routes_to_its_own_view() {
        for (index, tab) in EXPECTED_TABS.iter().enumerate() {
            for other in &EXPECTED_TABS[index + 1..] {
                assert_ne!(
                    tab.meta().view as usize,
                    other.meta().view as usize,
                    "{tab:?} and {other:?} share a view route"
                );
            }
        }
    }

    #[test]
    fn outer_scroll_partition_matches_dual_track_views() {
        // Fixed-height IDE viewports manage their own internal scrolling.
        const FIXED_HEIGHT: [ActiveTab; 5] = [
            ActiveTab::SerialDebug,
            ActiveTab::ProtocolAnalysis,
            ActiveTab::PacketBuilder,
            ActiveTab::DataViz,
            ActiveTab::SimulationLab,
        ];
        for tab in EXPECTED_TABS {
            assert_eq!(
                tab.meta().outer_scroll,
                !FIXED_HEIGHT.contains(&tab),
                "{tab:?} has the wrong outer-scroll route"
            );
        }
    }

    #[test]
    fn document_tabs_keep_independent_scroll_positions() {
        let ctx = egui::Context::default();
        let mut state = super::AppState::new();
        let mut render = |tab: ActiveTab| {
            let mut scroll_id = None;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(640.0, 180.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        scroll_id = Some(ui.make_persistent_id(egui::Id::new((
                            "document_viewport_scroll",
                            tab as usize,
                        ))));
                        tab.render_view(ui, &mut state);
                    });
                },
            );
            let id = scroll_id.unwrap();
            let scroll =
                egui::scroll_area::State::load(&ctx, id).expect("rendered document scroll state");
            (id, scroll)
        };

        let (dashboard_id, mut dashboard_scroll) = render(ActiveTab::Dashboard);
        dashboard_scroll.offset.y = 120.0;
        dashboard_scroll.store(&ctx, dashboard_id);

        let (nn_id, mut nn_scroll) = render(ActiveTab::NnTuning);
        assert_eq!(nn_scroll.offset.y, 0.0);
        nn_scroll.offset.y = 80.0;
        nn_scroll.store(&ctx, nn_id);

        assert_eq!(render(ActiveTab::Dashboard).1.offset.y, 120.0);
        assert_eq!(render(ActiveTab::NnTuning).1.offset.y, 80.0);
    }
}
