use super::*;
use gpui::component::{WindowExt, table::ColumnSort};
use gpui::test::TestWindowExt;
use gpui::{AnyWindowHandle, TestAppContext, point, size};
use pintle_gpui_kit::shell::workspace::SplitDirection;
fn open_empty(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Lightship>) {
    cx.update(|cx| {
        initialize(cx);
        gpui::open_window(chrome::window_options(cx), cx, |window, cx| {
            cx.new(|cx| Lightship::new(window, cx))
        })
        .unwrap()
    })
}
fn step(cx: &mut TestAppContext, handle: AnyWindowHandle, f: impl FnOnce(&mut Window, &mut App)) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        f(window, cx)
    })
    .unwrap();
}
fn active_page(app: &Entity<Lightship>, cx: &App) -> Entity<ResourcePage> {
    let workspace = app.read(cx).workspace.read(cx);
    workspace
        .page(workspace.active_view(cx).unwrap(), cx)
        .unwrap()
        .clone()
        .downcast::<ResourcePage>()
        .unwrap()
}
fn seed(page: &Entity<ResourcePage>, cx: &mut App) {
    let table = page.read(cx).table.clone();
    table.update(cx,|table,cx|{let rows=table.delegate_mut();rows.rows=catalog::fixtures(&rows.cluster,rows.resource);rows.objects=rows.rows.iter().map(|r|(r.id.clone(),serde_json::json!({"metadata":{"uid":r.id,"name":r.name,"namespace":r.namespace}}))).collect();rows.status="Read-only · test fixture".into();rows.rebuild();cx.notify();});
}
fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Lightship>) {
    let (handle, app) = open_empty(cx);
    step(cx, handle, |window, cx| {
        let manager = app.read(cx).connections.clone();
        manager.update(cx, |m, cx| {
            m.settings.connections.push(backend::config::Connection {
                id: "Development".into(),
                name: "Development".into(),
                context: "test".into(),
                source: backend::config::Source::Files(vec![]),
                trusted_exec: None,
            });
            cx.notify();
        });
        let workspace = app.read(cx).workspace.clone();
        workspace.update(cx, |w, cx| {
            w.open(
                catalog::RESOURCES
                    .iter()
                    .find(|r| r.key == "deployments")
                    .unwrap()
                    .document("Development"),
                OpenMode::Permanent,
                window,
                cx,
            )
        });
        seed(&active_page(&app, cx), cx);
    });
    step(cx, handle, |_, _| {});
    (handle, app)
}
#[gpui_kit::test]
fn onboarding_has_no_demo_or_mutation_controls(cx: &mut TestAppContext) {
    let (handle, _) = open_empty(cx);
    step(cx, handle, |window, cx| {
        assert!(!window.find_all("add-first-cluster").is_empty());
        assert!(window.find_all("new-from-yaml").is_empty());
        window.click("add-first-cluster", cx);
    });
    step(cx, handle, |window, cx| {
        assert!(window.has_active_dialog(cx))
    });
}
#[gpui_kit::test]
fn settings_opens_in_place_and_closes_on_escape_with_motion_enabled(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    cx.update(|cx| cx.set_reduce_motion(false));
    let focus = cx.update(|cx| active_page(&app, cx).focus_handle(cx));
    let first = cx
        .update_window(handle, |_, window, cx| {
            focus.focus(window, cx);
            app.update(cx, |this, cx| this.settings(window, cx));
            window.render_frame(cx);
            window.find("surface").bounds()
        })
        .unwrap();
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(300));
    step(cx, handle, |window, cx| {
        assert_eq!(window.find("surface").bounds(), first);
        window.press("escape", cx);
        assert!(window.find_all("surface").is_empty());
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(300));
    step(cx, handle, |window, cx| {
        assert!(focus.contains_focused(window, cx))
    });
}

#[gpui_kit::test]
fn rounded_regions_resize_and_reclaim_their_gutters(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let (sidebar_key, panel_key) = if cfg!(target_os = "macos") {
        ("cmd-b", "cmd-j")
    } else {
        ("ctrl-b", "ctrl-j")
    };
    step(cx, handle, |window, cx| {
        let sidebar = window.find("lightship-sidebar").bounds();
        let editor = window.find("lightship-editor").bounds();
        let status = window.find("workspace-status").bounds();
        assert!(window.find_all("activity-bar").is_empty());
        assert_eq!(sidebar.left(), px(4.));
        assert_eq!(editor.top(), sidebar.top());
        assert_eq!(editor.bottom(), status.top() - px(4.));
        assert_eq!(editor.right(), window.viewport_size().width - px(4.));
        assert_eq!(editor.left() - sidebar.right(), px(6.));
        let divider = point(sidebar.right() + px(3.), sidebar.center().y);
        window.drag(divider, divider + point(px(45.), px(0.)), cx);
        let resized = window.find("lightship-sidebar").bounds();
        assert!((resized.size.width - sidebar.size.width - px(45.)).abs() < px(2.));
        active_page(&app, cx).focus_handle(cx).focus(window, cx);
        window.press(panel_key, cx);
    });
    step(cx, handle, |window, cx| {
        let panel = window.find("lightship-panel").bounds();
        let editor = window.find("lightship-editor").bounds();
        assert_eq!(panel.left(), editor.left());
        assert_eq!(panel.right(), editor.right());
        assert_eq!(panel.top() - editor.bottom(), px(6.));
        let divider = point(panel.center().x, panel.top() - px(3.));
        window.drag(divider, divider - point(px(0.), px(34.)), cx);
        let resized = window.find("lightship-panel").bounds();
        assert!((resized.size.height - panel.size.height - px(34.)).abs() < px(2.));
        window.press(sidebar_key, cx);
    });
    step(cx, handle, |window, cx| {
        assert!(window.find_all("lightship-sidebar").is_empty());
        assert_eq!(window.find("lightship-panel").bounds().left(), px(4.));
        assert_eq!(window.find("lightship-editor").bounds().left(), px(4.));
        window.press(panel_key, cx);
        window.press(sidebar_key, cx);
    });
    step(cx, handle, |window, cx| {
        assert!(window.find_all("lightship-panel").is_empty());
        let editor = window.find("lightship-editor").bounds();
        assert_eq!(
            editor.bottom(),
            window.find("workspace-status").bounds().top() - px(4.)
        );
        assert_eq!(
            editor.left() - window.find("lightship-sidebar").bounds().right(),
            px(6.)
        );
        assert!(
            active_page(&app, cx)
                .focus_handle(cx)
                .contains_focused(window, cx)
        );
        window.click("command-search", cx);
    });
    step(cx, handle, |window, _| {
        assert!(!window.find_all("workspace-command-palette").is_empty())
    });
}
#[gpui_kit::test]
fn selection_filter_numeric_sort_and_copy(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let page = cx.update(|cx| active_page(&app, cx));
    let table = cx.update(|cx| page.read(cx).table.clone());
    step(cx, handle, |window, cx| {
        assert!(window.find_all("floating-action-bar").is_empty());
        window.click("select-visible", cx);
    });
    step(cx, handle, |window, cx| {
        assert_eq!(table.read(cx).delegate().selected.len(), 29);
        assert!(!app.read(cx).layout.read(cx).panel_visible);
        assert!(!window.find_all("bulk-copy-names").is_empty());
        assert!(window.find_all("bulk-delete").is_empty());
        window.click("bulk-copy-names", cx);
        assert!(
            cx.read_from_clipboard()
                .unwrap()
                .text()
                .unwrap()
                .contains("development-")
        );
        table.update(cx, |table, cx| {
            let rows = table.delegate_mut();
            rows.namespaces.insert("apps".into());
            rows.query = "API".into();
            rows.sort = Some((3, ColumnSort::Descending));
            rows.rebuild();
            assert!(rows.hidden_selected_count() > 0);
            assert!(
                rows.visible
                    .iter()
                    .all(|i| rows.rows[*i].namespace.as_deref() == Some("apps"))
            );
            cx.notify();
        });
    });
    step(cx, handle, |window, cx| {
        window.click("bulk-clear", cx);
        assert!(table.read(cx).delegate().selected.is_empty());
    });
}
#[gpui_kit::test]
fn namespace_checkboxes_filter_immediately_and_names_select_exclusively(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let table = cx.update(|cx| active_page(&app, cx).read(cx).table.clone());
    step(cx, handle, |window, cx| {
        window.click("namespace-filter", cx);
        assert_eq!(window.find("namespace-check:*").checked(), Some(true));
        assert_eq!(window.find("namespace-check:apps").checked(), Some(false));
        window.click("namespace-check:apps", cx);
        assert_eq!(
            window.find("namespace-filter").label(),
            Some("Namespace: apps")
        );
        assert_eq!(table.read(cx).delegate().visible.len(), 7);
        window.click("namespace-check:monitoring", cx);
        assert_eq!(window.find("namespace-check:apps").checked(), Some(true));
        assert_eq!(
            window.find("namespace-check:monitoring").checked(),
            Some(true)
        );
        assert_eq!(window.find("namespace-check:*").checked(), Some(false));
        assert_eq!(
            window.find("namespace-filter").label(),
            Some("Namespaces: 2")
        );
        let rows = table.read(cx).delegate();
        assert_eq!(rows.visible.len(), 14);
        assert!(rows.visible.iter().all(|i| matches!(
            rows.rows[*i].namespace.as_deref(),
            Some("apps" | "monitoring")
        )));
        window.click("namespace-only:monitoring", cx);
        assert!(window.find_all("namespace-options").is_empty());
        assert_eq!(
            table.read(cx).delegate().single_namespace(),
            Some("monitoring")
        );
        window.click("namespace-filter", cx);
        window.click("namespace-check:monitoring", cx);
        assert_eq!(window.find("namespace-check:*").checked(), Some(true));
        assert_eq!(table.read(cx).delegate().visible.len(), 29);
        window.click("namespace-check:apps", cx);
        window.click("namespace-check:*", cx);
        assert_eq!(window.find("namespace-check:apps").checked(), Some(false));
        window.click("namespace-check:apps", cx);
        table.update(cx, |t, cx| {
            t.delegate_mut().replace(backend::Snapshot {
                objects: vec![],
                status: "Connected".into(),
            });
            cx.notify();
        });
    });
    step(cx, handle, |window, cx| {
        assert_eq!(window.find("namespace-check:apps").checked(), Some(true));
        assert!(window.find_all("namespace-check:monitoring").is_empty());
        window.click("namespace-only:*", cx);
        assert!(window.find_all("namespace-options").is_empty());
        assert_eq!(
            window.find("namespace-filter").label(),
            Some("Namespace: all")
        );
    });
}

#[gpui_kit::test]
fn pod_namespace_selection_combines_with_search_and_status(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    step(cx, handle, |window, cx| {
        let doc = catalog::RESOURCES
            .iter()
            .find(|r| r.key == "pods")
            .unwrap()
            .document("Development");
        app.read(cx)
            .workspace
            .clone()
            .update(cx, |ws, cx| ws.open(doc, OpenMode::Permanent, window, cx));
        seed(&active_page(&app, cx), cx);
    });
    step(cx, handle, |window, cx| {
        window.click("namespace-filter", cx);
        window.click("namespace-check:monitoring", cx);
        window.click("namespace-check:apps", cx);
        window.press("escape", cx);
        window.click("table-filter", cx);
        window.input("monitoring", cx);
    });
    step(cx, handle, |window, cx| {
        assert_eq!(
            active_page(&app, cx)
                .read(cx)
                .table
                .read(cx)
                .delegate()
                .query,
            "monitoring"
        );
        window.click("status-filter", cx);
        let mut menu = window.within("popup-menu");
        assert_eq!(menu.find(2usize).label(), Some("Running"));
        menu.click(2usize, cx);
        let page = active_page(&app, cx);
        let rows = page.read(cx).table.read(cx).delegate();
        assert_eq!(rows.namespaces.len(), 2);
        assert_eq!(rows.visible.len(), 1);
        let result = &rows.rows[rows.visible[0]];
        assert_eq!(result.namespace.as_deref(), Some("monitoring"));
        assert!(result.healthy);
    });
}

#[gpui_kit::test]
fn multiple_namespaces_open_unscoped_yaml_from_toolbar_and_command(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    let resources = cx.update(|cx| workspace.read(cx).active_view(cx).unwrap());
    step(cx, handle, |window, cx| {
        window.click("namespace-filter", cx);
        window.click("namespace-check:apps", cx);
        window.click("namespace-check:monitoring", cx);
        window.press("escape", cx);
        window.click("apply-yaml", cx);
    });
    for command in [false, true] {
        step(cx, handle, |window, cx| {
            if command {
                workspace.update(cx, |ws, cx| ws.select(resources, window, cx));
                app.update(cx, |app, cx| app.apply_yaml(window, cx));
            }
            let ws = workspace.read(cx);
            assert_eq!(
                ws.document(ws.active_view(cx).unwrap(), cx)
                    .unwrap()
                    .key
                    .0
                    .as_ref(),
                "Development/apply-yaml:_"
            );
        });
    }
}

#[gpui_kit::test]
fn independent_split_preview_permanent_and_retained_state(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    step(cx, handle, |window, cx| {
        workspace.update(cx, |w, cx| {
            w.open(
                catalog::RESOURCES
                    .iter()
                    .find(|r| r.key == "pods")
                    .unwrap()
                    .document("Development"),
                OpenMode::Preview,
                window,
                cx,
            )
        });
    });
    let view = cx.update(|cx| workspace.read(cx).active_view(cx).unwrap());
    let page = cx.update(|cx| active_page(&app, cx));
    step(cx, handle, |window, cx| {
        assert!(workspace.read(cx).is_preview(view, cx));
        workspace.update(cx, |w, cx| {
            w.open(
                catalog::RESOURCES
                    .iter()
                    .find(|r| r.key == "pods")
                    .unwrap()
                    .document("Development"),
                OpenMode::Permanent,
                window,
                cx,
            )
        });
        assert!(!workspace.read(cx).is_preview(view, cx));
        seed(&page, cx);
        window.click("namespace-filter", cx);
        window.click("namespace-only:apps", cx);
        workspace.update(cx, |w, cx| w.split(view, SplitDirection::Right, window, cx));
    });
    step(cx, handle, |_, cx| {
        let second = active_page(&app, cx);
        assert_ne!(page.entity_id(), second.entity_id());
        assert!(
            second
                .read(cx)
                .table
                .read(cx)
                .delegate()
                .namespaces
                .is_empty()
        );
        assert_eq!(
            page.read(cx).table.read(cx).delegate().single_namespace(),
            Some("apps")
        );
    });
}
#[gpui_kit::test]
fn palette_keyboard_escape_and_modal_isolation(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    step(cx, handle, |window, cx| window.click("select-visible", cx));
    step(cx, handle, |window, cx| {
        let page = active_page(&app, cx);
        page.focus_handle(cx).focus(window, cx);
        window.press("escape", cx);
    });
    step(cx, handle, |window, cx| {
        assert!(
            active_page(&app, cx)
                .read(cx)
                .table
                .read(cx)
                .delegate()
                .selected
                .is_empty()
        );
        window.click("select-visible", cx);
        app.update(cx, |app, cx| app.settings(window, cx));
        window.press("escape", cx);
    });
    step(cx, handle, |_, cx| {
        assert_eq!(
            active_page(&app, cx)
                .read(cx)
                .table
                .read(cx)
                .delegate()
                .selected
                .len(),
            29
        )
    });
}
#[test]
fn all_test_fixtures_are_deterministic_and_cluster_isolated() {
    let mut ids = std::collections::HashSet::new();
    for cluster in catalog::CLUSTERS {
        for resource in catalog::RESOURCES {
            let rows = catalog::fixtures(cluster, *resource);
            assert!(!rows.is_empty());
            assert_eq!(rows, catalog::fixtures(cluster, *resource));
            for row in rows {
                assert!(ids.insert(row.id));
                assert_eq!(row.cells.len(), resource.columns().len());
            }
        }
    }
}
#[gpui_kit::test]
fn every_resource_page_opens_without_fixture_dependency(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    for resource in catalog::RESOURCES {
        step(cx, handle, |window, cx| {
            workspace.update(cx, |w, cx| {
                w.open(
                    resource.document("Development"),
                    OpenMode::Preview,
                    window,
                    cx,
                )
            });
        });
        step(cx, handle, |_, cx| {
            if resource.key == "overview" {
                let workspace = app.read(cx).workspace.read(cx);
                assert!(
                    workspace
                        .page(workspace.active_view(cx).unwrap(), cx)
                        .unwrap()
                        .downcast::<OverviewPage>()
                        .is_ok()
                );
                return;
            }
            let page = active_page(&app, cx);
            assert_eq!(
                page.read(cx).table.read(cx).delegate().resource.key,
                resource.key
            );
        });
    }
}
#[gpui_kit::test]
fn bulk_overlay_preserves_viewport_scroll_and_pointer_targets(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let page = cx.update(|cx| active_page(&app, cx));
    let table = cx.update(|cx| page.read(cx).table.clone());
    for dimensions in [size(px(1440.), px(900.)), size(px(1024.), px(680.))] {
        cx.simulate_window_resize(handle, dimensions);
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            cx.update(|cx| theme::set_mode(mode, cx));
            step(cx, handle, |_, cx| {
                table.update(cx, |table, cx| table.scroll_to_row(28, cx))
            });
            let mut before = None;
            step(cx, handle, |window, cx| {
                before = Some((
                    window.find("resource-table-viewport").bounds(),
                    window.find(("resource-row", 28usize)).bounds(),
                    table
                        .read(cx)
                        .vertical_scroll_handle
                        .0
                        .borrow()
                        .base_handle
                        .offset(),
                    table.read(cx).horizontal_scroll_handle.offset(),
                ));
                window.click("select-visible", cx);
            });
            step(cx, handle, |window, cx| {
                let (viewport, row, vertical, horizontal) = before.unwrap();
                assert_eq!(window.find("resource-table-viewport").bounds(), viewport);
                assert_eq!(window.find(("resource-row", 28usize)).bounds(), row);
                assert_eq!(
                    table
                        .read(cx)
                        .vertical_scroll_handle
                        .0
                        .borrow()
                        .base_handle
                        .offset(),
                    vertical
                );
                assert_eq!(table.read(cx).horizontal_scroll_handle.offset(), horizontal);
                let bar = window.find("floating-action-bar").bounds();
                assert!(
                    row.bottom() > bar.top(),
                    "rows must continue underneath the overlay"
                );
                assert_eq!(bar.bottom(), viewport.bottom() - px(12.));
                // Click the bar's non-button surface above a real table row.
                window.click_at("floating-action-bar", point(px(8.), px(24.)), cx);
                assert!(
                    !app.read(cx).layout.read(cx).panel_visible,
                    "bar must occlude the row"
                );
                window.click("bulk-clear", cx);
            });
            step(cx, handle, |window, cx| {
                let (viewport, row, vertical, horizontal) = before.unwrap();
                assert!(window.find_all("floating-action-bar").is_empty());
                assert_eq!(window.find("resource-table-viewport").bounds(), viewport);
                assert_eq!(window.find(("resource-row", 28usize)).bounds(), row);
                assert_eq!(
                    table
                        .read(cx)
                        .vertical_scroll_handle
                        .0
                        .borrow()
                        .base_handle
                        .offset(),
                    vertical
                );
                assert_eq!(table.read(cx).horizontal_scroll_handle.offset(), horizontal);
            });
        }
    }
    step(cx, handle, |window, cx| window.click("select-visible", cx));
    let mut bar_before_scroll = None;
    let mut offset_before_scroll = None;
    step(cx, handle, |window, cx| {
        bar_before_scroll = Some(window.find("floating-action-bar").bounds());
        offset_before_scroll = Some(
            table
                .read(cx)
                .vertical_scroll_handle
                .0
                .borrow()
                .base_handle
                .offset(),
        );
        window.scroll(
            "resource-table-viewport",
            gpui::ScrollDelta::Pixels(point(px(0.), px(120.))),
            cx,
        );
    });
    step(cx, handle, |window, cx| {
        let bar = window.find("floating-action-bar").bounds();
        assert_eq!(Some(bar), bar_before_scroll);
        assert_ne!(
            Some(
                table
                    .read(cx)
                    .vertical_scroll_handle
                    .0
                    .borrow()
                    .base_handle
                    .offset()
            ),
            offset_before_scroll
        );
        window.scroll(
            "resource-table-viewport",
            gpui::ScrollDelta::Pixels(point(px(-120.), px(0.))),
            cx,
        );
    });
    step(cx, handle, |window, cx| {
        let bar = window.find("floating-action-bar").bounds();
        assert_eq!(Some(bar), bar_before_scroll);
        assert!(table.read(cx).horizontal_scroll_handle.offset().x < px(0.));
        let viewport = window.find("resource-table-viewport").bounds();
        // Transparent space next to the bar must still inspect a table row.
        let position = point(px(70.), bar.center().y - viewport.top());
        assert!(viewport.left() + position.x < bar.left());
        window.click_at("resource-table-viewport", position, cx);
    });
    step(cx, handle, |_, cx| {
        assert!(!app.read(cx).layout.read(cx).panel_visible);
        let workspace = app.read(cx).workspace.read(cx);
        let page = workspace
            .page(workspace.active_view(cx).unwrap(), cx)
            .unwrap();
        assert!(page.downcast::<DetailPage>().is_ok());
    });
}

#[gpui_kit::test]
fn onboarding_ignores_unselected_plugin_details_and_fits_both_sizes(cx: &mut TestAppContext) {
    let (handle, app) = open_empty(cx);
    step(cx, handle, |window, cx| {
        let config=backend::config::parse_yaml(&format!("apiVersion: v1\nkind: Config\nclusters:\n- name: cluster\n  cluster:\n    server: https://example.invalid\nusers:\n- name: cloud\n  user:\n    exec:\n      command: /usr/bin/true\n      args: [{}]\n      apiVersion: client.authentication.k8s.io/v1\n      interactiveMode: Never\ncontexts:\n- name: not-selected\n  context:\n    cluster: cluster\n    user: cloud\n",vec!["argument";200].join(","))).unwrap();
        let manager = app.read(cx).connections.clone();
        let form = cx.new(|cx| onboarding::AddCluster::new(manager, Vec::new(), window, cx));
        form.update(cx, |form, cx| form.set_test_candidates(config, cx));
        app.update(cx, |app, cx| app.open_add_cluster(form, window, cx));
    });
    for dimensions in [size(px(1440.), px(900.)), size(px(1024.), px(680.))] {
        cx.simulate_window_resize(handle, dimensions);
        step(cx, handle, |window, _| {
            let add = window.find("add-selected-clusters").bounds();
            assert!(add.bottom() < dimensions.height);
            assert!(window.find_all("trust:not-selected").is_empty());
        });
    }
}
#[gpui_kit::test]
fn refresh_updates_stable_ids_and_retains_filter_sort_selection(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let page = cx.update(|cx| active_page(&app, cx));
    let table = cx.update(|cx| page.read(cx).table.clone());
    step(cx, handle, |_, cx| {
        table.update(cx,|table,cx|{
        let rows=table.delegate_mut();let object=serde_json::json!({"metadata":{"uid":"stable","name":"app","namespace":"apps"},"spec":{"replicas":2},"status":{"readyReplicas":1}});
        rows.replace(backend::Snapshot{objects:vec![object.clone()],status:"Read-only".into()});let id=rows.rows[0].id.clone();rows.selected.insert(id.clone());rows.query="APP".into();rows.namespaces.insert("apps".into());rows.sort=Some((2,ColumnSort::Descending));
        let mut changed=object;changed["status"]["readyReplicas"]=serde_json::json!(2);rows.replace(backend::Snapshot{objects:vec![changed],status:"Read-only".into()});
        assert!(rows.selected.contains(&id));assert_eq!(rows.rows[0].cells[2].text,"2/2");assert_eq!(rows.visible.len(),1);assert_eq!(rows.query,"APP");assert!(rows.sort.is_some());
        rows.replace(backend::Snapshot{objects:vec![],status:"Read-only".into()});assert!(rows.selected.is_empty());cx.notify();
    })
    });
}

fn active_detail(app: &Entity<Lightship>, cx: &App) -> Entity<DetailPage> {
    let workspace = app.read(cx).workspace.read(cx);
    workspace
        .page(workspace.active_view(cx).unwrap(), cx)
        .unwrap()
        .downcast::<DetailPage>()
        .unwrap()
}
fn resource_cell(page: &Entity<ResourcePage>, cx: &App) -> String {
    let rows = page.read(cx).table.read(cx).delegate();
    format!("resource-cell:{}:1", rows.rows[rows.visible[0]].id)
}
fn deployment_detail() -> serde_json::Value {
    serde_json::json!({"apiVersion":"apps/v1","kind":"Deployment","metadata":{"name":"api","namespace":"apps","uid":"deployment-uid","creationTimestamp":"2026-10-01T00:00:00Z","labels":{"app":"api"},"annotations":{"description":"Application"}},"spec":{"replicas":2,"template":{"spec":{"containers":[{"name":"main","ports":[{"containerPort":3001}]}]}}},"status":{"readyReplicas":1,"updatedReplicas":2,"availableReplicas":1,"conditions":[{"type":"Available","status":"True"}]}})
}
#[gpui_kit::test]
fn row_click_opens_permanent_details_reuses_tab_and_retains_list(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    let (list, page) = cx.update(|cx| {
        (
            workspace.read(cx).active_view(cx).unwrap(),
            active_page(&app, cx),
        )
    });
    let table = cx.update(|cx| page.read(cx).table.clone());
    step(cx, handle, |window, cx| {
        table.update(cx, |table, cx| {
            let rows = table.delegate_mut();
            rows.query = "development".into();
            rows.namespaces.insert("apps".into());
            rows.sort = Some((1, ColumnSort::Descending));
            rows.rebuild();
            let id = rows.rows[rows.visible[0]].id.clone();
            rows.selected.insert(id);
            cx.notify();
        });
        window.click(resource_cell(&page, cx), cx);
    });
    let detail = cx.update(|cx| workspace.read(cx).active_view(cx).unwrap());
    step(cx, handle, |window, cx| {
        assert_ne!(detail, list);
        assert!(!workspace.read(cx).is_preview(detail, cx));
        assert!(
            workspace
                .read(cx)
                .page(detail, cx)
                .unwrap()
                .downcast::<DetailPage>()
                .is_ok()
        );
        assert_eq!(workspace.read(cx).groups(cx)[0].views.len(), 2);
        assert!(!app.read(cx).layout.read(cx).panel_visible);
        workspace.update(cx, |w, cx| w.select(list, window, cx));
    });
    step(cx, handle, |window, cx| {
        let rows = table.read(cx).delegate();
        assert_eq!(rows.query, "development");
        assert_eq!(rows.single_namespace(), Some("apps"));
        assert_eq!(rows.selected.len(), 1);
        assert!(rows.sort.is_some());
        window.click(resource_cell(&page, cx), cx);
    });
    step(cx, handle, |_, cx| {
        assert_eq!(workspace.read(cx).active_view(cx), Some(detail));
        assert_eq!(workspace.read(cx).groups(cx)[0].views.len(), 2);
    });
}
#[gpui_kit::test]
fn keyboard_selection_does_not_open_until_enter_and_menu_opens_details(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    let page = cx.update(|cx| active_page(&app, cx));
    let list = cx.update(|cx| workspace.read(cx).active_view(cx).unwrap());
    step(cx, handle, |window, cx| {
        page.read(cx).table.focus_handle(cx).focus(window, cx);
        window.press("down", cx);
    });
    step(cx, handle, |window, cx| {
        assert_eq!(workspace.read(cx).active_view(cx), Some(list));
        window.press("enter", cx);
    });
    step(cx, handle, |window, cx| {
        assert!(
            workspace
                .read(cx)
                .page(workspace.read(cx).active_view(cx).unwrap(), cx)
                .unwrap()
                .downcast::<DetailPage>()
                .is_ok()
        );
        workspace.update(cx, |w, cx| w.select(list, window, cx));
    });
    step(cx, handle, |window, cx| {
        let rows = page.read(cx).table.read(cx).delegate();
        let id = rows.rows[rows.visible[1]].id.clone();
        page.read(cx).table.clone().update(cx, |table, cx| {
            table.scroll_to_col(table.delegate().resource.columns().len() + 1, cx);
        });
        window.render_frame(cx);
        window.click(format!("actions:{id}"), cx);
    });
    step(cx, handle, |window, cx| {
        window.press("down", cx);
        window.press("enter", cx);
    });
    step(cx, handle, |_, cx| {
        assert_eq!(workspace.read(cx).groups(cx)[0].views.len(), 3);
        assert!(
            active_detail(&app, cx)
                .read(cx)
                .target
                .name()
                .contains("development")
        );
    });
}
#[gpui_kit::test]
fn detail_splits_keep_subtabs_independent_and_hide_secrets_when_hidden(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    step(cx, handle, |window, cx| {
        let object = serde_json::json!({"kind":"Secret","metadata":{"name":"credentials","namespace":"apps","uid":"secret-uid"},"data":{"token":"private-value"}});
        app.update(cx, |app, cx| {
            app.open_resource(
                &Inspect {
                    cluster: "Development".into(),
                    key: "secrets".into(),
                    object: object.clone(),
                },
                window,
                cx,
            )
        });
        active_detail(&app, cx).update(cx, |page, cx| {
            page.set_test_detail(object, serde_json::json!({"items":[]}), cx)
        });
    });
    let first = cx.update(|cx| workspace.read(cx).active_view(cx).unwrap());
    step(cx, handle, |window, cx| {
        window.click("reveal-values", cx);
        window.click("detail-tab:YAML", cx);
        assert!(active_detail(&app, cx).read(cx).revealed);
        workspace.update(cx, |w, cx| {
            w.split(first, SplitDirection::Right, window, cx)
        });
    });
    step(cx, handle, |window, cx| {
        let second = active_detail(&app, cx);
        assert!(!second.read(cx).revealed);
        assert!(second.read(cx).tab == detail_page::DetailTab::Overview);
        let left = workspace
            .read(cx)
            .page(first, cx)
            .unwrap()
            .downcast::<DetailPage>()
            .unwrap();
        assert!(left.read(cx).tab == detail_page::DetailTab::Yaml);
        workspace.update(cx, |w, cx| {
            w.select(first, window, cx);
            let doc = catalog::RESOURCES
                .iter()
                .find(|r| r.key == "services")
                .unwrap()
                .document("Development");
            w.open(doc, OpenMode::Permanent, window, cx);
        });
    });
    step(cx, handle, |_, cx| {
        let left = workspace
            .read(cx)
            .page(first, cx)
            .unwrap()
            .downcast::<DetailPage>()
            .unwrap();
        assert!(!left.read(cx).revealed);
    });
}
#[gpui_kit::test]
fn cluster_rename_and_removal_update_and_close_detail_documents(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    step(cx, handle, |window, cx| {
        app.update(cx, |app, cx| {
            app.open_resource(
                &Inspect {
                    cluster: "Development".into(),
                    key: "deployments".into(),
                    object: deployment_detail(),
                },
                window,
                cx,
            )
        })
    });
    let detail = cx.update(|cx| workspace.read(cx).active_view(cx).unwrap());
    step(cx, handle, |_, cx| {
        app.read(cx).connections.clone().update(cx, |m, cx| {
            m.settings.connections[0].name = "Renamed".into();
            cx.notify();
        });
    });
    step(cx, handle, |_, cx| {
        assert!(
            workspace
                .read(cx)
                .document(detail, cx)
                .unwrap()
                .context
                .starts_with("Renamed / apps")
        );
        app.read(cx).connections.clone().update(cx, |m, cx| {
            m.settings.connections.clear();
            cx.notify();
        });
    });
    step(cx, handle, |_, cx| {
        assert!(workspace.read(cx).groups(cx).is_empty());
        assert!(app.read(cx).detail_routes.borrow().is_empty());
    });
}
#[gpui_kit::test]
fn overview_rows_open_category_list_instead_of_synthetic_detail(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    step(cx, handle, |window, cx| {
        app.update(cx, |app, cx| {
            app.open_resource(
                &Inspect {
                    cluster: "Development".into(),
                    key: "overview".into(),
                    object: serde_json::json!({"name":"Services","count":3}),
                },
                window,
                cx,
            )
        })
    });
    step(cx, handle, |_, cx| {
        assert_eq!(
            active_page(&app, cx).read(cx).table.read(cx).delegate().key,
            "services"
        );
        assert!(app.read(cx).detail_routes.borrow().is_empty());
    });
}
#[gpui_kit::test]
fn detail_cards_and_tabs_fit_both_themes_sizes_and_narrow_splits(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    step(cx, handle, |window, cx| {
        app.update(cx, |app, cx| {
            app.open_resource(
                &Inspect {
                    cluster: "Development".into(),
                    key: "deployments".into(),
                    object: deployment_detail(),
                },
                window,
                cx,
            )
        });
        active_detail(&app, cx).update(cx, |page, cx| {
            page.set_test_detail(deployment_detail(), serde_json::json!({"items":[]}), cx)
        });
    });
    for dimensions in [size(px(1440.), px(900.)), size(px(1024.), px(680.))] {
        cx.simulate_window_resize(handle, dimensions);
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            cx.update(|cx| theme::set_mode(mode, cx));
            step(cx, handle, |window, _| {
                let page = window.find("resource-detail-page").bounds();
                let header = window.find("resource-detail-tabs").bounds();
                let summary = window.find("detail-summary").bounds();
                assert!(header.bottom() < page.bottom());
                assert!(summary.size.width <= page.size.width);
                assert!(page.bottom() <= dimensions.height);
                assert!(window.find_all("start-logs").is_empty());
                assert!(!window.find_all("recent-events").is_empty());
            });
        }
    }
    step(cx, handle, |window, cx| {
        let view = workspace.read(cx).active_view(cx).unwrap();
        workspace.update(cx, |w, cx| w.split(view, SplitDirection::Right, window, cx));
        active_detail(&app, cx).update(cx, |page, cx| {
            page.set_test_detail(deployment_detail(), serde_json::json!({"items":[]}), cx)
        });
    });
    step(cx, handle, |window, _| {
        assert_eq!(window.find_all("resource-detail-page").len(), 2);
    });
}

fn active_overview(app: &Entity<Lightship>, cx: &App) -> Entity<OverviewPage> {
    let workspace = app.read(cx).workspace.read(cx);
    workspace
        .page(workspace.active_view(cx).unwrap(), cx)
        .unwrap()
        .downcast::<OverviewPage>()
        .unwrap()
}
fn dashboard(
    cx: &mut TestAppContext,
) -> (AnyWindowHandle, Entity<Lightship>, Entity<OverviewPage>) {
    let (handle, app) = open(cx);
    step(cx, handle, |window, cx| {
        app.read(cx).workspace.clone().update(cx, |w, cx| {
            w.open(
                catalog::RESOURCES
                    .iter()
                    .find(|r| r.key == "overview")
                    .unwrap()
                    .document("Development"),
                OpenMode::Permanent,
                window,
                cx,
            );
        });
        active_overview(&app, cx).update(cx, |page, cx| {
            page.set_test_state(backend::overview::tests::state(chrono::Utc::now()), cx)
        });
    });
    step(cx, handle, |_, _| {});
    step(cx, handle, |_, _| {});
    let page = cx.update(|cx| active_overview(&app, cx));
    (handle, app, page)
}
#[gpui_kit::test]
fn overview_dashboard_has_real_cards_charts_and_responsive_layout(cx: &mut TestAppContext) {
    let (handle, _, _) = dashboard(cx);
    for dimensions in [size(px(1440.), px(900.)), size(px(1024.), px(680.))] {
        cx.simulate_window_resize(handle, dimensions);
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            cx.update(|cx| theme::set_mode(mode, cx));
            step(cx, handle, |_, _| {});
            step(cx, handle, |_, _| {});
            step(cx, handle, |window, _| {
                assert!(window.find_all("resource-table-viewport").is_empty());
                let page = window.find("cluster-overview-page").bounds();
                let nodes = window.find("overview-nodes").bounds();
                let pods = window.find("overview-pods").bounds();
                let cpu = window.find("overview-cpu").bounds();
                assert_eq!(nodes.top(), pods.top());
                if dimensions.width == px(1440.) {
                    assert_eq!(cpu.top(), nodes.top());
                } else {
                    assert!(cpu.top() > nodes.top());
                }
                for id in [
                    "overview-nodes",
                    "overview-pods",
                    "overview-cpu",
                    "overview-memory",
                    "overview-cpu-requests",
                    "overview-memory-requests",
                    "overview-cpu-chart",
                    "overview-memory-chart",
                ] {
                    let bounds = window.find(id).bounds();
                    assert!(bounds.left() >= page.left());
                    assert!(bounds.right() <= page.right() + px(1.));
                }
                assert_eq!(window.find("overview-nodes").label(), Some("NODES: 2"));
                assert_eq!(window.find("overview-pods").label(), Some("PODS: 4 / 96"));
                assert!(window.find("overview-header").bounds().bottom() < page.bottom());
            });
        }
    }
}
#[gpui_kit::test]
fn overview_navigation_cards_namespace_link_and_event_open_documents(cx: &mut TestAppContext) {
    let (handle, app, page) = dashboard(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    let overview = cx.update(|cx| workspace.read(cx).active_view(cx).unwrap());
    step(cx, handle, |window, cx| window.click("overview-nodes", cx));
    step(cx, handle, |window, cx| {
        assert_eq!(
            active_page(&app, cx).read(cx).table.read(cx).delegate().key,
            "nodes"
        );
        workspace.update(cx, |w, cx| w.select(overview, window, cx));
    });
    step(cx, handle, |window, cx| {
        window.click("overview-namespaces", cx)
    });
    step(cx, handle, |window, cx| {
        assert_eq!(
            active_page(&app, cx).read(cx).table.read(cx).delegate().key,
            "namespaces"
        );
        assert!(!workspace.read(cx).groups(cx)[0].views.iter().any(|view| {
            workspace.read(cx).document(*view, cx).unwrap().key.0 == "Development/pods"
        }));
        workspace.update(cx, |w, cx| w.select(overview, window, cx));
        page.update(cx, |page, cx| {
            page.scroll.set_offset(point(px(0.), px(-10000.)));
            cx.notify();
        });
    });
    step(cx, handle, |window, cx| {
        window.click(("overview-event", 0usize), cx);
    });
    step(cx, handle, |_, cx| {
        assert_eq!(active_detail(&app, cx).read(cx).target.name(), "event-0")
    });
}
#[gpui_kit::test]
fn overview_split_keeps_scroll_independent_and_retains_snapshot(cx: &mut TestAppContext) {
    let (handle, app, first) = dashboard(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    cx.simulate_window_resize(handle, size(px(1024.), px(680.)));
    step(cx, handle, |window, cx| {
        let view = workspace.read(cx).active_view(cx).unwrap();
        workspace.update(cx, |w, cx| w.split(view, SplitDirection::Right, window, cx));
        active_overview(&app, cx).update(cx, |page, cx| {
            page.set_test_state(backend::overview::tests::state(chrono::Utc::now()), cx)
        });
    });
    step(cx, handle, |_, _| {});
    step(cx, handle, |_, _| {});
    step(cx, handle, |window, cx| {
        assert_eq!(window.find_all("cluster-overview-page").len(), 2);
        let second = active_overview(&app, cx);
        assert_ne!(first.entity_id(), second.entity_id());
        first.update(cx, |page, cx| {
            page.scroll.set_offset(point(px(0.), px(-200.)));
            cx.notify();
        });
        assert_eq!(second.read(cx).scroll.offset().y, px(0.));
        assert!(first.read(cx).scroll.offset().y < px(0.));
        assert_eq!(first.read(cx).state.cpu_history.len(), 3);
        assert_eq!(second.read(cx).state.cpu_history.len(), 3);
    });
}
#[gpui_kit::test]
fn overview_partial_errors_do_not_show_fake_zeroes_or_hide_other_cards(cx: &mut TestAppContext) {
    let (handle, _, page) = dashboard(cx);
    step(cx, handle, |_, cx| {
        page.update(cx, |page, cx| {
            let mut state = backend::overview::tests::state(chrono::Utc::now());
            let snapshot = state.snapshot.as_mut().unwrap();
            snapshot.cpu = Err("Metrics coverage 1/2 nodes".into());
            snapshot.namespaces = Err("Forbidden".into());
            snapshot.events = Err("Forbidden".into());
            page.set_test_state(state, cx);
        })
    });
    step(cx, handle, |window, _| {
        assert_eq!(window.find("overview-cpu").label(), Some("CPU: —"));
        assert_eq!(window.find("overview-memory").label(), Some("MEMORY: 19%"));
        assert!(!window.find_all("overview-recent-events").is_empty());
    });
}

#[gpui_kit::test]
fn data_draft_keeps_tab_navigation_and_guards_close_and_quit(cx: &mut TestAppContext) {
    use pintle_gpui_kit::shell::workspace::{CloseScope, OpenMode};
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    step(cx, handle, |window, cx| {
        let object = serde_json::json!({"kind":"ConfigMap","metadata":{"name":"config","namespace":"apps","uid":"cm-id","resourceVersion":"1"},"data":{"config.yaml":"replicas: 1\n"}});
        app.update(cx, |app, cx| {
            app.open_resource(
                &Inspect {
                    cluster: "Development".into(),
                    key: "configmaps".into(),
                    object: object.clone(),
                },
                window,
                cx,
            )
        });
        active_detail(&app, cx).update(cx, |page, cx| {
            page.set_test_detail(object, serde_json::json!({"items":[]}), cx)
        });
    });
    step(cx, handle, |window, cx| window.click("detail-tab:Data", cx));
    step(cx, handle, |window, cx| {
        window.click_at("data-value-editor", point(px(90.), px(18.)), cx);
        window.press("secondary-a", cx);
        window.input("replicas: 2", cx);
    });
    cx.run_until_parked();
    let detail = cx.update(|cx| active_detail(&app, cx));
    let view = cx.update(|cx| workspace.read(cx).active_view(cx).unwrap());
    cx.update(|cx| {
        assert!(
            detail
                .read(cx)
                .data_editor
                .as_ref()
                .unwrap()
                .read(cx)
                .dirty()
        )
    });
    step(cx, handle, |window, cx| {
        workspace.update(cx, |w, cx| {
            w.open(
                pintle_gpui_kit::shell::workspace::Document::new(
                    "Development/services",
                    "Services",
                    "Development",
                ),
                OpenMode::Permanent,
                window,
                cx,
            );
        })
    });
    step(cx, handle, |window, cx| {
        assert!(window.find_all("confirm-accept").is_empty());
        workspace.update(cx, |w, cx| w.select(view, window, cx));
    });
    step(cx, handle, |window, cx| {
        workspace.update(cx, |w, cx| w.close(view, CloseScope::One, window, cx));
    });
    cx.run_until_parked();
    step(cx, handle, |window, cx| {
        assert!(workspace.read(cx).page(view, cx).is_some());
        window.click("confirm-cancel", cx);
    });
    cx.run_until_parked();
    step(cx, handle, |window, cx| {
        window.press("secondary-q", cx);
    });
    cx.run_until_parked();
    step(cx, handle, |window, cx| {
        assert!(!window.find_all("confirm-accept").is_empty());
        window.click("confirm-cancel", cx);
    });
    cx.run_until_parked();
    step(cx, handle, |window, cx| {
        assert!(!app.read(cx).closing);
        workspace.update(cx, |w, cx| w.close(view, CloseScope::One, window, cx));
    });
    cx.run_until_parked();
    step(cx, handle, |window, cx| window.click("confirm-accept", cx));
    cx.run_until_parked();
    cx.update(|cx| assert!(workspace.read(cx).page(view, cx).is_none()));
}

#[gpui_kit::test]
fn removing_connection_confirms_data_drafts_before_changing_settings(cx: &mut TestAppContext) {
    let (handle, app) = open(cx);
    step(cx, handle, |window, cx| {
        let object = serde_json::json!({"kind":"ConfigMap","metadata":{"name":"config","namespace":"apps","uid":"cm-id","resourceVersion":"1"},"data":{"config.yaml":"replicas: 1\n"}});
        app.update(cx, |app, cx| {
            app.open_resource(
                &Inspect {
                    cluster: "Development".into(),
                    key: "configmaps".into(),
                    object: object.clone(),
                },
                window,
                cx,
            )
        });
        active_detail(&app, cx).update(cx, |page, cx| {
            page.set_test_detail(object, serde_json::json!({"items":[]}), cx)
        });
    });
    step(cx, handle, |window, cx| window.click("detail-tab:Data", cx));
    step(cx, handle, |window, cx| {
        window.click_at("data-value-editor", point(px(90.), px(18.)), cx);
        window.press("secondary-a", cx);
        window.input("replicas: 2", cx);
    });
    cx.run_until_parked();
    let detail = cx.update(|cx| active_detail(&app, cx));
    step(cx, handle, |window, cx| {
        app.update(cx, |app, cx| app.manage_clusters(window, cx))
    });
    step(cx, handle, |window, cx| {
        window.click("remove:Development", cx);
        window.click("confirm-accept", cx)
    });
    cx.run_until_parked();
    step(cx, handle, |window, cx| {
        assert_eq!(
            app.read(cx).connections.read(cx).settings.connections.len(),
            1
        );
        window.click("confirm-cancel", cx);
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(
            detail
                .read(cx)
                .data_editor
                .as_ref()
                .unwrap()
                .read(cx)
                .dirty()
        )
    });
    step(cx, handle, |window, cx| {
        window.click("remove:Development", cx);
        window.click("confirm-accept", cx)
    });
    cx.run_until_parked();
    step(cx, handle, |window, cx| window.click("confirm-accept", cx));
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(
            app.read(cx)
                .connections
                .read(cx)
                .settings
                .connections
                .is_empty()
        );
        assert!(
            app.read(cx)
                .workspace
                .read(cx)
                .groups(cx)
                .iter()
                .flat_map(|g| &g.views)
                .all(|id| app
                    .read(cx)
                    .workspace
                    .read(cx)
                    .document(*id, cx)
                    .unwrap()
                    .key
                    .0
                    .as_ref()
                    == "app/clusters")
        );
    });
}

#[gpui_kit::test]
fn apply_yaml_toolbar_opens_permanent_document_with_namespace_and_independent_split(
    cx: &mut TestAppContext,
) {
    let (handle, app) = open(cx);
    let workspace = cx.update(|cx| app.read(cx).workspace.clone());
    step(cx, handle, |window, cx| {
        window.click("namespace-filter", cx);
        window.click("namespace-only:apps", cx);
        window.render_frame(cx);
        window.click("apply-yaml", cx);
    });
    let mut original = None;
    step(cx, handle, |window, cx| {
        let view = workspace.read(cx).active_view(cx).unwrap();
        assert!(!workspace.read(cx).is_preview(view, cx));
        assert_eq!(
            workspace
                .read(cx)
                .document(view, cx)
                .unwrap()
                .key
                .0
                .as_ref(),
            "Development/apply-yaml:apps"
        );
        let page = workspace
            .read(cx)
            .page(view, cx)
            .unwrap()
            .downcast::<yaml_page::YamlPage>()
            .unwrap();
        original = Some(page.entity_id());
        workspace.update(cx, |workspace, cx| {
            workspace.split(view, SplitDirection::Right, window, cx)
        });
    });
    step(cx, handle, |_, cx| {
        let view = workspace.read(cx).active_view(cx).unwrap();
        let page = workspace
            .read(cx)
            .page(view, cx)
            .unwrap()
            .downcast::<yaml_page::YamlPage>()
            .unwrap();
        assert_ne!(Some(page.entity_id()), original);
        assert!(!page.read(cx).dirty());
    });
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "Captures native Metal fixtures when LIGHTSHIP_CAPTURE_DIR is supplied"]
fn capture_desktop_fixtures() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("LIGHTSHIP_CAPTURE_DIR").expect("set LIGHTSHIP_CAPTURE_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = gpui::HeadlessAppContext::with_platform(
        std::sync::Arc::new(gpui_apple::AppleTextSystem::new()),
        std::sync::Arc::new(gpui::assets::AllAssets),
        gpui::platform::current_headless_renderer,
    );
    h.update(|cx| {
        initialize(cx);
        cx.set_reduce_motion(true);
    });
    for (width, height) in [(1440, 900), (1024, 680)] {
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            let (handle, app) = h.update(|cx| {
                let mut opt = chrome::window_options(cx);
                opt.window_bounds = Some(gpui::WindowBounds::Windowed(gpui::Bounds::new(
                    point(px(0.), px(0.)),
                    size(px(width as f32), px(height as f32)),
                )));
                let (handle, app) =
                    gpui::open_window(opt, cx, |w, cx| cx.new(|cx| Lightship::new(w, cx))).unwrap();
                app.read(cx).connections.clone().update(cx, |m, cx| {
                    m.settings.connections.push(backend::config::Connection {
                        id: "e2e".into(),
                        name: "e2e-cluster".into(),
                        context: "e2e".into(),
                        source: backend::config::Source::Files(vec![]),
                        trusted_exec: None,
                    });
                    cx.notify()
                });
                theme::set_mode(mode, cx);
                (handle, app)
            });
            for screen in [
                "start", "Overview", "Nodes", "Pods", "detail", "rollout", "slices", "manage",
                "add", "settings", "terminal", "split",
            ] {
                h.update_window(handle, |_, w, cx| {
                    if w.has_active_dialog(cx) {
                        w.close_dialog(cx);
                    }
                    match screen {
                        "Overview" | "Nodes" | "Pods" => {
                            if screen == "Overview" {
                                app.read(cx).navigation.clone().update(cx, |nav, cx| {
                                    nav.toggle_node(&"e2e".into(), cx);
                                    if !nav.is_expanded(&"e2e/Workloads".into(), cx) {
                                        nav.toggle_node(&"e2e/Workloads".into(), cx);
                                    }
                                });
                            }
                            let doc = pintle_gpui_kit::shell::workspace::Document::new(
                                format!("e2e/{}", screen.to_lowercase()).as_str(),
                                screen,
                                "e2e-cluster",
                            );
                            app.read(cx)
                                .workspace
                                .clone()
                                .update(cx, |ws, cx| ws.open(doc, OpenMode::Permanent, w, cx));
                            if screen=="Nodes" {seed(&active_page(&app,cx),cx);} else if screen == "Pods" {
                                let page = active_page(&app, cx);
                                if let Some(file) = std::env::var_os("LIGHTSHIP_REFERENCE_PODS") {
                                    let pods: Vec<serde_json::Value> =
                                        serde_json::from_slice(&std::fs::read(file).unwrap())
                                            .unwrap();
                                    page.read(cx).table.clone().update(cx, |table, cx| {
                                        let rows = table.delegate_mut();
                                        rows.rows = pods
                                            .into_iter()
                                            .map(|p| {
                                                let v = |k: &str| {
                                                    p[k].as_str().unwrap_or("—").to_owned()
                                                };
                                                catalog::Row {
                                                    id: format!("{}/{}", v("ns"), v("name")),
                                                    name: v("name"),
                                                    namespace: Some(v("ns")),
                                                    healthy: p["status"] == "Running",
                                                    cells: vec![
                                                        catalog::Cell::text(v("name")),
                                                        catalog::Cell::text(v("ns")),
                                                        catalog::Cell::text(v("status")),
                                                        catalog::Cell::text(v("ready")),
                                                        catalog::Cell::number(
                                                            p["restarts"].as_u64().unwrap(),
                                                        ),
                                                        catalog::Cell::text(v("cpu")),
                                                        catalog::Cell::text(v("mem")),
                                                        catalog::Cell::text(v("node")),
                                                        catalog::Cell::text(v("age")),
                                                    ],
                                                }
                                            })
                                            .collect();
                                        rows.status = "Connected · watching".into();
                                        rows.rebuild();
                                        cx.notify();
                                    });
                                } else {
                                    seed(&page, cx)
                                }
                            } else {
                                active_overview(&app, cx).update(cx, |p, cx| {
                                    p.set_test_state(
                                        backend::overview::tests::state(chrono::Utc::now()),
                                        cx,
                                    )
                                });
                            }
                        }
                        "detail" => {
                            let object = deployment_detail();
                            app.update(cx, |p, cx| {
                                p.open_resource(
                                    &Inspect {
                                        cluster: "e2e".into(),
                                        key: "deployments".into(),
                                        object: object.clone(),
                                    },
                                    w,
                                    cx,
                                )
                            });
                            active_detail(&app, cx).update(cx, |p, cx| {
                                p.set_test_detail(object, serde_json::json!({"items":[]}), cx)
                            });
                        }
                        "rollout" | "slices" => {
                            use serde_json::json;
                            let svc=screen=="slices";
                            let key=if svc {"services"} else {"deployments"};
                            let mut parent=deployment_detail();
                            let pod=json!({"metadata":{"uid":"pod","namespace":"apps","name":"api-7d85b-2xrk9","ownerReferences":[{"uid":"rs","controller":true}]},"spec":{"containers":[{"name":"main"}]},"status":{"phase":"Running","containerStatuses":[{"ready":true}]}});
                            parent["spec"]["template"]["spec"]["containers"][0]["image"]=json!("api:1.4.2");
                            if svc {parent["kind"]=json!("Service");parent["apiVersion"]=json!("v1");}
                            let object=parent.clone();
                            let backend=backend::tests::mock_backend(move|r|{
                                let v=match r.uri().path(){
                                    path if path.ends_with("/api")=>parent.clone(),
                                    path if path.ends_with("/endpointslices")=>json!({"items":[{"metadata":{"name":"api-k26b9","namespace":"apps","labels":{"kubernetes.io/service-name":"api"}},"ports":[{"port":8080}],"addressType":"IPv4","endpoints":[{"addresses":["10.20.0.9"],"conditions":{"ready":true},"targetRef":{"kind":"Pod","name":"api-7d85b-2xrk9","uid":"pod"}},{"addresses":["10.20.0.6"],"conditions":{"ready":false,"terminating":true}}]}]}),
                                    path if path.ends_with("/replicasets")=>json!({"items":[{"metadata":{"uid":"rs","name":"api-7d85b","namespace":"apps","annotations":{"deployment.kubernetes.io/revision":"3"},"ownerReferences":[{"uid":"deployment-uid","controller":true}]},"spec":{"template":parent["spec"]["template"],"replicas":2},"status":{"readyReplicas":1}}]}),
                                    _=>json!({"items":[pod]})
                                };(200,v.to_string())
                            });
                            let data=backend::tests::await_result(&mut backend.relations("test",key,object.clone())).unwrap();
                            app.update(cx,|p,cx|p.open_resource(&Inspect{cluster:"e2e".into(),key:key.into(),object:object.clone()},w,cx));
                            active_detail(&app,cx).update(cx,|p,cx|{
                                p.set_test_detail(object,json!({"items":[]}),cx);
                                p.set_test_relations(data,cx);
                            });
                        }
                        "split" => {
                            app.update(cx, |p, cx| p.toggle_panel(w, cx));
                            let ws = app.read(cx).workspace.clone();
                            ws.update(cx, |ws, cx| {
                                let pods = ws
                                    .groups(cx)
                                    .into_iter()
                                    .flat_map(|g| g.views)
                                    .find(|id| {
                                        ws.document(*id, cx)
                                            .is_some_and(|doc| doc.key.0.as_ref() == "e2e/pods")
                                    })
                                    .unwrap();
                                ws.select(pods, w, cx);
                                ws.split(pods, SplitDirection::Right, w, cx);
                            });
                            seed(&active_page(&app, cx), cx);
                        }
                        "manage" => app.update(cx, |p, cx| p.manage_clusters(w, cx)),
                        "add" => app.update(cx, |p, cx| p.add_cluster(w, cx)),
                        "settings" => app.update(cx, |p, cx| p.settings(w, cx)),
                        "terminal" => app.update(cx, |p, cx| p.toggle_panel(w, cx)),
                        _ => {}
                    }
                })
                .unwrap();
                h.run_until_parked();
                h.update_window(handle, |_, w, cx| {
                    w.render_frame(cx);
                    w.render_frame(cx);
                })
                .unwrap();
                h.capture_screenshot(handle)
                    .unwrap()
                    .save(dir.join(format!(
                        "{width}-{}-{screen}.png",
                        if mode.is_dark() { "dark" } else { "light" }
                    )))
                    .unwrap();
            }
            h.update_window(handle, |_, w, _| w.remove_window())
                .unwrap();
        }
    }
}
