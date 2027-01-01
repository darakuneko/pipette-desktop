// SPDX-License-Identifier: GPL-2.0-or-later
//! The scenes of the gallery.

use gpui_kit::{
    AnyElement, App, Bounds, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, point,
    prelude::FluentBuilder as _, px, size,
};
use pipette_ui::assets::IconName;
use pipette_ui::components::{
    Banner, BannerTone, Button, ButtonVariant, ChangeEntity as _, Checkbox, ConfirmButton, DisclosureRow,
    Icon, IconButton, IconButtonTone, ListRow, ListSide, Modal, ModalBody, ModalFooter, ModalHeader,
    ModalHeaderStyle, ModalHeight, NameInput, NumberInput, Popover, PopoverAlign, PopoverSide,
    RemStyled as _, RowList, Select, SelectKind, Side, Slider, TabBar, TabPanel, TabStyle, TextArea,
    TextInput, Toggle, ToggleRow, Tooltip, TooltipAlign,
};
use pipette_ui::i18n::Translate as _;
use pipette_ui::metrics::{
    ICON_LG, ICON_MD, MODAL_HEIGHT_70VH, MODAL_HEIGHT_80VH, MODAL_LG, MODAL_SETTINGS_MAX_HEIGHT, MODAL_SM,
    TEXT_XS, space,
};
use pipette_ui::shell::{StatusBar, WindowShell, status_separator};
use pipette_ui::theme::ActivePalette as _;

use super::{Gallery, Scene};

pub fn section(title: &'static str, cx: &App) -> gpui_kit::Div {
    div().flex().flex_col().items_start().gap(space(2.)).child(
        div()
            .text_size(TEXT_XS)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.palette().content_muted)
            .child(title),
    )
}

pub fn row() -> gpui_kit::Div {
    div().flex().flex_wrap().items_center().gap(space(2.))
}

impl Gallery {
    fn buttons(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let mut rows = section("Buttons", cx);
        for chunk in ButtonVariant::ALL.chunks(6) {
            rows = rows.child(row().children(chunk.iter().map(|variant| {
                let name = format!("{variant:?}");
                Button::new(SharedString::from(name.clone()), name).variant(*variant)
            })));
        }
        let gallery = cx.entity();
        rows.child(
            row()
                .child(
                    Button::new("disabled-primary", "Disabled")
                        .variant(ButtonVariant::Primary)
                        .disabled(true),
                )
                .child(Button::new("disabled-secondary", "Disabled").disabled(true))
                .child(Button::new("with-icon", cx.t("common.load")).icon(IconName::Download))
                .child(
                    Button::icon_only("icon-only", IconName::Undo2, "Undo")
                        .variant(ButtonVariant::ToolbarInactive),
                )
                .child(IconButton::new("close", IconName::X, cx.t("common.close")).size(ICON_LG))
                .child(IconButton::new("warn", IconName::Info, "Info").tone(IconButtonTone::Warning))
                .child(IconButton::new("muted", IconName::Download, "Download").tone(IconButtonTone::Muted))
                .child(IconButton::new("trash", IconName::Trash2, "Delete").tone(IconButtonTone::Danger))
                .child(
                    ConfirmButton::new(
                        "confirm",
                        cx.t("common.reset"),
                        cx.t("common.confirmReset"),
                        self.confirm.confirming,
                    )
                    .on_click(move |_, _, cx| {
                        gallery.change(cx, |this, _| {
                            let _ = this.confirm.trigger();
                        })
                    }),
                )
                .child(ConfirmButton::new(
                    "confirming",
                    cx.t("common.reset"),
                    cx.t("common.confirmReset"),
                    true,
                ))
                .child(Icon::new(IconName::LoaderCircle).spinning()),
        )
    }

    fn toggles_and_selects(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let (toggles, choices, languages, checks) = (cx.entity(), cx.entity(), cx.entity(), cx.entity());
        section("Toggles, checkboxes, inputs, selects", cx)
            .child(
                row()
                    .child(
                        Toggle::new("on", "On", self.on)
                            .on_change(move |on, _, cx| toggles.change(cx, |this, _| this.on = on)),
                    )
                    .child(Toggle::new("off", "Off", false))
                    .child(Toggle::new("on-disabled", "On, disabled", true).disabled(true))
                    .child(Toggle::new("off-disabled", "Off, disabled", false).disabled(true))
                    .child(div().w(space(4.)))
                    .child(
                        Checkbox::new("check", "Shift", self.checked)
                            .on_change(move |on, _, cx| checks.change(cx, |this, _| this.checked = on)),
                    )
                    .child(Checkbox::new("uncheck", "Ctrl", false))
                    .child(Checkbox::new("check-off", "Alt", true).disabled(true)),
            )
            .child(
                row()
                    .child(
                        div().w(space(48.)).child(
                            TextInput::new("empty", &self.input, "Search")
                                .placeholder(cx.t("common.searchPlaceholder")),
                        ),
                    )
                    .child(div().w(space(48.)).child(TextInput::new("filled", &self.filled, "Name")))
                    .child(
                        div()
                            .w(space(48.))
                            .child(TextInput::new("locked", &self.filled, "Name").disabled(true)),
                    )
                    .child(NumberInput::new("number", &self.number, "Zoom"))
                    .child(div().w(space(32.)).child(NameInput::new("name", &self.filled, "Name")))
                    .child(
                        div().w(space(32.)).child(NameInput::new("name-bold", &self.filled, "Name").bold()),
                    ),
            )
            .child(
                row()
                    .child(
                        Select::new("view", "Basic Tab View", self.views.clone(), self.choice.clone())
                            .kind(SelectKind::Form)
                            .on_change(move |value, _, cx| {
                                let value = value.clone();
                                choices.change(cx, |this, _| this.choice = value)
                            }),
                    )
                    .child(
                        Select::new("view-off", "Basic Tab View", self.views.clone(), "iso").disabled(true),
                    )
                    .child(
                        Select::new("layout", "Keyboard Layout", self.layouts.clone(), self.language.clone())
                            .kind(SelectKind::Footer)
                            .on_change(move |value, _, cx| {
                                let value = value.clone();
                                languages.change(cx, |this, _| this.language = value)
                            }),
                    )
                    .child(
                        Select::new("panel", "Basic Tab View", self.views.clone(), "jis")
                            .kind(SelectKind::Panel),
                    ),
            )
    }

    fn tabs(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let pick = |field: fn(&mut Self) -> &mut SharedString| {
            let gallery = cx.entity();
            move |tab: &SharedString, _: &mut Window, cx: &mut App| {
                let tab = tab.clone();
                gallery.change(cx, |this, _| *field(this) = tab)
            }
        };
        let frame = || div().w(space(96.)).flex().flex_col();
        section("Tabs", cx).child(
            row()
                .items_start()
                .child(
                    frame().child(
                        TabBar::new("modal-tabs", self.tab.clone())
                            .style(TabStyle::Modal)
                            .tab("tools", "Tools")
                            .tab("data", "Connect")
                            .tab("about", "About")
                            .on_change(pick(|this| &mut this.tab)),
                    ),
                )
                .child(
                    frame().child(
                        TabBar::new("picker-tabs", self.picker_tab.clone())
                            .style(TabStyle::Picker)
                            .tab("basic", "Basic")
                            .tab("layers", "Layers")
                            .tab("system", "System")
                            .on_change(pick(|this| &mut this.picker_tab)),
                    ),
                )
                .child(
                    frame().child(
                        TabBar::new("pack-tabs", self.pack_tab.clone())
                            .style(TabStyle::Pack)
                            .tab("installed", cx.t("common.installed"))
                            .tab("hub", cx.t("common.findOnHub"))
                            .on_change(pick(|this| &mut this.pack_tab)),
                    ),
                )
                .child(
                    frame().child(
                        TabBar::new("overlay-tabs", self.overlay_tab.clone())
                            .style(TabStyle::Overlay)
                            .tab("keys", "Keys")
                            .tab("view", "View")
                            .on_change(pick(|this| &mut this.overlay_tab)),
                    ),
                ),
        )
    }

    fn controls(&mut self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let banners = div()
            .flex()
            .flex_col()
            .child(
                Banner::new("update", BannerTone::Warning, cx.t("sync.updateBanner.message"))
                    .child(Button::new("download", cx.t("sync.updateBanner.openDownloadPage")))
                    .on_dismiss(|_, _| {}),
            )
            .child(Banner::new("protocol", BannerTone::Danger, cx.t("error.protocolVersion")))
            .child(
                Banner::new("error", BannerTone::Error, cx.t("error.unsavedChanges")).on_dismiss(|_, _| {}),
            );
        let color = cx.palette().content;
        div().flex().flex_col().child(banners).child(
            div()
                .flex()
                .flex_col()
                .gap(space(4.))
                .p(space(4.))
                .child(self.buttons(cx))
                .child(self.toggles_and_selects(cx))
                .child(self.tabs(cx))
                .child(section("Icons", cx).child(
                    row().children(
                        IconName::ALL.iter().map(|icon| Icon::new(*icon).size(ICON_MD).color(color)),
                    ),
                )),
        )
    }

    fn forms(&mut self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let (rows, group) = (cx.entity(), cx.entity());
        let column = || div().flex().flex_col().gap(space(3.)).w(space(100.)).h_full();
        div()
            .flex()
            .gap(space(6.))
            .p(space(4.))
            .flex_1()
            .min_h_0()
            .child(
                column()
                    .child(section("Setting rows", cx))
                    .child(
                        ToggleRow::new("launch", "Launch at Login", self.on)
                            .description("Start Pipette automatically when you sign in")
                            .on_change(move |on, _, cx| rows.change(cx, |this, _| this.on = on)),
                    )
                    .child(
                        ToggleRow::new("hidden", "Start Hidden in Tray", false)
                            .description("Launch in the tray")
                            .disabled(true),
                    )
                    .child(ToggleRow::new("save-unnamed", "Save Unnamed", true))
                    .child(section("Slider", cx))
                    .child(row().w_full().child("Brightness").child(Slider::new(
                        "slider",
                        &self.slider,
                        "Brightness",
                    )))
                    .child(section("Textarea", cx))
                    .child(TextArea::new("textarea", &self.textarea, "Macro").placeholder("JSON")),
            )
            .child(
                column()
                    .child(section("Disclosure rows", cx))
                    .child(DisclosureRow::new("group", "Favorites (3)", self.group_open).on_toggle(
                        move |_, cx| group.change(cx, |this, _| this.group_open = !this.group_open),
                    ))
                    .children(self.group_open.then(|| {
                        DisclosureRow::new("inner-group", "Tap Dance (12)", false).indent(space(4.))
                    })),
            )
            .child(column().child(section("Row list, 500 rows", cx)).child(RowList::new(
                "packs",
                "Packs",
                500,
                space(10.),
                |i, _, _| {
                    ListRow::new()
                        .active(i == 1)
                        .child(div().flex_1().child(format!("Pack {i}")))
                        .child(
                            Button::new(SharedString::from(format!("delete-{i}")), "Delete")
                                .variant(ButtonVariant::SegmentInactive),
                        )
                        .into_any_element()
                },
            )))
    }

    /// The keys of the screenshot script focus the first control of this
    /// scene, then the next ones.
    fn overlays(&mut self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let at = |left: f32, top: f32| div().absolute().left(space(left)).top(space(top));
        let (open, close) = (cx.entity(), cx.entity());
        let key = Bounds::new(point(px(640.), px(120.)), size(px(44.), px(44.)));
        let bubble = self.bubble.clone();
        let palette = cx.palette();
        let targets = (0..8u8).map(|i| {
            let bubble = bubble.clone();
            let bounds = Bounds::new(point(px(640. + 48. * f32::from(i)), px(400.)), size(px(44.), px(44.)));
            div()
                .id(("tile", usize::from(i)))
                .absolute()
                .left(bounds.left())
                .top(bounds.top())
                .size(bounds.size.width)
                .border_rem(1.)
                .border_color(palette.key_border)
                .bg(palette.key_bg)
                .on_hover(move |hovered, window, cx| {
                    bubble.update(cx, |bubble, cx| {
                        if *hovered {
                            bubble.show("M0: a ⏎ Delay 10ms ⏎ b", bounds, window, cx);
                        } else {
                            bubble.hide(cx);
                        }
                    })
                })
        });
        let popover = self.popover.map(|(side, align)| {
            Popover::new("popover", "Key", key)
                .on_close(move |_, cx| close.change(cx, |this, _| this.popover = None))
                .side(side)
                .align(align)
                .p(space(3.))
                .gap(space(2.))
                .child("A popover anchored to a key")
                .child(Button::new("popover-ok", "OK"))
        });
        div()
            .relative()
            .flex_1()
            .child(
                at(40., 20.).child(Tooltip::new(
                    "tip",
                    "Undo (Ctrl+Z)",
                    Button::icon_only("tip-button", IconName::Undo2, "Undo")
                        .variant(ButtonVariant::ToolbarInactive),
                )),
            )
            .child(at(80., 20.).child(Select::new(
                "view",
                "Basic Tab View",
                self.views.clone(),
                self.choice.clone(),
            )))
            .child(
                at(120., 40.).child(
                    Select::new("layout", "Keyboard Layout", self.layouts.clone(), self.language.clone())
                        .kind(SelectKind::Footer),
                ),
            )
            .child(at(0., 70.).child(Tooltip::new(
                "tip-edge",
                "A longer tooltip next to the edge of the window: it is kept inside and wraps at its widest.",
                Button::new("tip-edge-button", "Edge"),
            )))
            .child(
                at(40., 100.).child(
                    Tooltip::new("tip-right", "Zoom in", Button::new("tip-right-button", "Right"))
                        .side(Side::Right),
                ),
            )
            .children(
                [
                    ("Top", Side::Top, TooltipAlign::Start),
                    ("Left", Side::Left, TooltipAlign::Center),
                    ("Bottom", Side::Bottom, TooltipAlign::End),
                ]
                .into_iter()
                .zip([20., 40., 60.])
                .map(|((name, side, align), left)| {
                    let text = format!("{side:?}, {align:?}");
                    let trigger = Button::new(SharedString::from(format!("{name}-button")), name);
                    at(left, 125.)
                        .child(Tooltip::new(SharedString::from(name), text, trigger).side(side).align(align))
                }),
            )
            .children([(40., ListSide::Above), (80., ListSide::Auto), (120., ListSide::Below)].map(
                |(left, side)| {
                    let id = SharedString::from(format!("many-{side:?}"));
                    at(left, 150.).child(Select::new(id, "Many", self.many.clone(), "150").opens(side))
                },
            ))
            .child(div().absolute().left(key.left()).top(key.top()).child(
                Button::new("key", "K").w(key.size.width).h(key.size.height).on_click(move |_, _, cx| {
                    open.change(cx, |this, _| {
                        this.popover = match this.popover {
                            None => Some((PopoverSide::Below, PopoverAlign::Start)),
                            Some((PopoverSide::Below, _)) => Some((PopoverSide::Above, PopoverAlign::End)),
                            Some((PopoverSide::Above, _)) => None,
                        }
                    })
                }),
            ))
            .children(targets)
            .child(bubble)
            .children(popover)
    }

    fn settings_row(label: &'static str, description: &'static str, on: bool) -> ToggleRow {
        ToggleRow::new(label, label, on).description(description)
    }

    fn modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let gallery = cx.entity();
        let rows = [
            ("Launch at Login", "Start Pipette automatically when you sign in", false),
            ("Restore Last Session", "Reconnect the last keyboard at launch", true),
            ("Stay in System Tray", "Closing the window keeps Pipette running", false),
            ("MCP Integration", "Let MCP clients read and change your keyboard", false),
            ("Debug Mode", "Write a log file for troubleshooting", false),
            ("Auto Move", "Move to the next key after choosing one", true),
            ("Separate Shift in Key Picker", "Show shifted keys on their own", true),
            ("Layer List Open", "Open the layer list on connect", true),
        ];
        Modal::new("settings", cx.t("settings.title"))
            .width(MODAL_SM)
            .on_close(|_, _| {})
            .height(ModalHeight::AtMost(MODAL_SETTINGS_MAX_HEIGHT, MODAL_HEIGHT_70VH))
            .child(
                ModalHeader::new(cx.t("settings.title"), "settings-close", |_, _| {})
                    .style(ModalHeaderStyle::Tabbed),
            )
            .child(
                TabBar::new("settings-tabs", self.tab.clone())
                    .tab("tools", cx.t("settings.tabTools"))
                    .tab("data", cx.t("settings.tabData"))
                    .tab("about", cx.t("settings.tabAbout"))
                    .on_change(move |tab, _, cx| {
                        let tab = tab.clone();
                        gallery.change(cx, |this, _| this.tab = tab)
                    }),
            )
            .child(
                TabPanel::new("settings-panel", self.tab.clone(), self.tab.clone())
                    .pt(space(4.))
                    .gap(space(3.))
                    .children(
                        rows.map(|(label, description, on)| Self::settings_row(label, description, on)),
                    ),
            )
            .child(
                ModalFooter::new()
                    .divided()
                    .child(Button::new("cancel", cx.t("common.cancel")))
                    .child(Button::new("save", cx.t("common.save")).variant(ButtonVariant::Primary)),
            )
            .into_any_element()
    }

    /// A confirmation over a list modal.
    fn stack(&mut self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let list = Modal::new("list", "Key Labels")
            .width(MODAL_LG)
            .height(ModalHeight::Fraction(MODAL_HEIGHT_80VH))
            .child(ModalHeader::new("Key Labels", "list-close", |_, _| {}).style(ModalHeaderStyle::Divided))
            .child(
                ModalBody::new("list-body").px(space(4.)).py(space(2.)).gap(space(2.)).children(
                    (0..20).map(|i| ListRow::new().flex_none().child(format!("Key label pack {i}"))),
                ),
            );
        let confirm = Modal::new("confirm-delete", "Delete")
            .width(MODAL_SM)
            .height(ModalHeight::Content)
            .p(space(6.))
            .child(
                ModalHeader::new("Delete the pack?", "confirm-close", |_, _| {})
                    .style(ModalHeaderStyle::Plain),
            )
            .child(div().child("The pack is removed from this computer and from sync."))
            .child(
                ModalFooter::new()
                    .px(space(0.))
                    .pb(space(0.))
                    .mt(space(3.))
                    .child(Button::new("keep-it", cx.t("common.cancel")))
                    .child(Button::new("delete-it", cx.t("common.delete")).variant(ButtonVariant::Danger)),
            );
        [list.into_any_element(), confirm.into_any_element()]
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = StatusBar::new("status-bar")
            .left("GPK60-63R")
            .left(status_separator(cx))
            .left(div().text_color(cx.palette().accent).child(cx.t("statusBar.locked")))
            .right(
                Select::new("status-layout", "Keyboard Layout", self.layouts.clone(), "qwerty")
                    .kind(SelectKind::Footer),
            )
            .right(status_separator(cx))
            .right(Button::new("analyze", cx.t("app.analyzeTab")).variant(ButtonVariant::StatusBarInactive))
            .right(
                Button::new("typing", cx.t("statusBar.typingTestShort"))
                    .variant(ButtonVariant::StatusBarActive),
            )
            .right(
                Button::new("disconnect", cx.t("common.disconnect")).variant(ButtonVariant::StatusBarDanger),
            );
        let scene = self.scene;
        let content = div().flex().flex_col().flex_1().min_h_0().map(|this| match scene {
            Scene::Overlays => this.child(self.overlays(cx)),
            Scene::Forms => this.child(self.forms(cx)),
            Scene::Tokens => this.child(self.tokens(window, cx)),
            _ => this.child(self.controls(cx)),
        });
        let modals: Vec<AnyElement> = match scene {
            Scene::Modal => vec![self.modal(cx)],
            Scene::Stack => self.stack(cx).into(),
            _ => Vec::new(),
        };
        WindowShell::new(pipette_ui::app::APP_TITLE).status_bar(status).child(content).children(modals)
    }
}
