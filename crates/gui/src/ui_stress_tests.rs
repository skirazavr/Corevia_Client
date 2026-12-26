//! Headless UI stress, chaos, large-dataset, animation, and network-drop tests for `corevia-gui`.
//!
//! Drives the real `App::update` and `App::view` state machine without requiring a GPU or OS
//! window, verifying zero panics, clean offline/reconnect recovery, and responsive rendering across
//! all 20 pages, modals, search highlighters, seasonal themes, and animation frames.

use super::*;
use crate::views::notifications::ToastTone;
use corevia_api::SessionEvent;
use corevia_core::clients::ClientEntry;
use corevia_core::orders::OrderEntry;
use corevia_core::pagination::PageResult;
use corevia_core::products::ProductEntry;
use corevia_core::season::{Season, SeasonMode};
use corevia_core::session::{Session, User};

const ALL_PAGES: [Page; 20] = [
    Page::Dashboard,
    Page::Assistant,
    Page::Chats,
    Page::Clients,
    Page::Companies,
    Page::Products,
    Page::Leads,
    Page::Quotes,
    Page::Deals,
    Page::Payments,
    Page::Documents,
    Page::Tasks,
    Page::Reports,
    Page::Users,
    Page::Scheduler,
    Page::Audit,
    Page::Webhooks,
    Page::Customization,
    Page::Profile,
    Page::Appearance,
];

fn build_test_app(authenticated: bool) -> (App, window::Id) {
    let main_id = window::Id::unique();
    let api = ApiClient::new("http://127.0.0.1:9").expect("build test api client");
    let now = Instant::now();

    let mut shell = Shell::new();
    if authenticated {
        let session = Session {
            id: "1".to_string(),
            display_name: "Admin Stress".to_string(),
            username: "admin".to_string(),
            has_avatar: false,
            can_view_finance: true,
            can_administer: true,
            protected_user: true,
        };
        shell.session = session;
    }

    let app = App {
        api,
        splash_window: None,
        splash_prepared: true,
        splash_revealed: true,
        splash_frames: 10,
        splash: Splash::new(),
        main_window: Some(main_id),
        main_hwnd: None,
        main_focused: true,
        main_minimized: false,
        main_prepared: true,
        main_revealed: true,
        main_frames: 10,
        maximized: true,
        login: Login::new(),
        setup: Setup::new(),
        settings: Settings::new(theme::ThemeMode::Dark),
        authenticated,
        ws_session_epoch: 1,
        ws_had_disconnect: false,
        ws_page_tx: std::sync::Arc::new(std::sync::Mutex::new(None)),
        auth_progress: Animation::new(authenticated)
            .easing(Easing::EaseInOutCubic)
            .duration(Duration::from_millis(560)),
        theme_anim: Animation::new(false)
            .easing(Easing::EaseInOutCubic)
            .duration(Duration::from_millis(280)),
        season_prev: Season::None,
        season_anim: Animation::new(true)
            .easing(Easing::EaseInOutCubic)
            .duration(Duration::from_millis(420)),
        focus_login_pending: false,
        ai_stream_handle: None,
        now,
        started_at: now,
        shell,
        shortcuts_open: false,
        screen_locked: false,
        lock_password: String::new(),
        lock_error: String::new(),
        lock_busy: false,
        clipboard_secret_seq: 0,
        ui_scale: 1.0,
        celebrate_since: None,
        last_activity: now,
    };

    (app, main_id)
}

fn synthetic_orders(count: usize) -> PageResult<OrderEntry> {
    let items: Vec<OrderEntry> = (0..count)
        .map(|i| OrderEntry {
            id: format!("ord-{i}"),
            company_id: "comp-1".to_string(),
            company_name: "Corevia Holdings GmbH".to_string(),
            client_id: format!("cli-{}", i % 100),
            client_name: format!("Client Organization #{i} ООО"),
            order_number: format!("26.{i:04}"),
            status: if i % 5 == 0 {
                "CANCELLED".to_string()
            } else {
                "ACTIVE".to_string()
            },
            closed: i % 3 == 0,
            net_amount: (i as f64) * 12.5,
            vat_amount: (i as f64) * 2.5,
            total_amount: (i as f64) * 15.0,
            items: Vec::new(),
            created_at: "2026-12-26T12:00:00Z".to_string(),
            updated_at: "2026-12-26T12:00:00Z".to_string(),
            created_display: "26.12.2026, 12:00".to_string(),
            created_date_only: "26.12.2026".to_string(),
            created_ts: 1_798_286_400_000 + i as i64,
            faktura_exists: i % 2 == 0,
            assigned_to_id: "1".to_string(),
            assigned_to_name: "Admin Stress".to_string(),
        })
        .collect();
    PageResult {
        content: items,
        current_page: 0,
        size: count,
        total_elements: count,
        total_pages: 1,
    }
}

fn synthetic_clients(count: usize) -> PageResult<ClientEntry> {
    let items: Vec<ClientEntry> = (0..count)
        .map(|i| ClientEntry {
            id: format!("cli-{i}"),
            name: format!("Solstice Dynamics UAB #{i} — Компания"),
            vat_id: format!("LT1000{i:05}"),
            registration_number: format!("REG-{i:06}"),
            country: "Lithuania".to_string(),
            address: format!("Vilnius Tech Park {i}"),
            email: format!("finance{i}@solstice.example"),
            phone: format!("+370 600 {i:05}"),
            signatory: format!("Director #{i}"),
            created_at: "2026-12-26T12:00:00Z".to_string(),
            updated_at: "2026-12-26T12:00:00Z".to_string(),
        })
        .collect();
    PageResult {
        content: items,
        current_page: 0,
        size: count,
        total_elements: count,
        total_pages: 1,
    }
}

fn synthetic_products(count: usize) -> PageResult<ProductEntry> {
    let items: Vec<ProductEntry> = (0..count)
        .map(|i| ProductEntry {
            id: format!("prod-{i}"),
            sku: format!("SKU-{i:05}"),
            name: format!("Industrial CNC Module v{i}"),
            description: format!("High-precision component #{i} for stress benchmark"),
            category: if i % 2 == 0 {
                "Automation".to_string()
            } else {
                "Electronics".to_string()
            },
            unit: "pcs".to_string(),
            default_price: 49.95 + (i as f64) * 3.15,
            currency: "EUR".to_string(),
        })
        .collect();
    PageResult {
        content: items,
        current_page: 0,
        size: count,
        total_elements: count,
        total_pages: 1,
    }
}

fn synthetic_users(count: usize) -> PageResult<User> {
    let items: Vec<User> = (0..count)
        .map(|i| User {
            id: format!("u-{i}"),
            username: format!("user_{i}"),
            first_name: Some(format!("First{i}")),
            last_name: if i % 4 == 0 {
                None
            } else {
                Some(format!("Last{i}"))
            },
            role: if i == 0 {
                "ADMIN".to_string()
            } else {
                "MANAGER".to_string()
            },
            protected_user: i == 0,
            categories: vec!["Sales".to_string(), "VIP".to_string()],
            has_avatar: false,
        })
        .collect();
    PageResult {
        content: items,
        current_page: 0,
        size: count,
        total_elements: count,
        total_pages: 1,
    }
}

#[test]
fn stress_all_20_pages_rapid_navigation_and_rendering() {
    let (mut app, main_id) = build_test_app(true);
    let mut t = app.now;

    for cycle in 0..5 {
        let _ = app.update(Message::SidebarToggleCollapse);
        for &page in &ALL_PAGES {
            t += Duration::from_millis(16);
            let _ = app.update(Message::Navigate(page));
            let _ = app.update(Message::Tick(t));
            drop(app.view(main_id));
        }
        let _ = app.update(Message::SystemThemeChanged(cycle % 2 == 1));
    }
}

#[test]
fn stress_massive_datasets_render_across_all_views() {
    let (mut app, main_id) = build_test_app(true);

    let _ = app.update(Message::OrdersLoaded(Ok(synthetic_orders(500))));
    let _ = app.update(Message::ClientsLoaded(Ok(synthetic_clients(500))));
    let _ = app.update(Message::ProductsLoaded(Ok(synthetic_products(500))));
    let _ = app.update(Message::UsersLoaded(Ok(synthetic_users(200))));

    for &page in &[
        Page::Dashboard,
        Page::Deals,
        Page::Clients,
        Page::Products,
        Page::Users,
        Page::Payments,
        Page::Leads,
        Page::Quotes,
        Page::Tasks,
        Page::Reports,
    ] {
        let _ = app.update(Message::Navigate(page));
        drop(app.view(main_id));
    }
}

#[test]
fn stress_search_highlighting_edge_cases_and_huge_queries() {
    let (mut app, main_id) = build_test_app(true);
    let _ = app.update(Message::OrdersLoaded(Ok(synthetic_orders(120))));
    let _ = app.update(Message::ClientsLoaded(Ok(synthetic_clients(120))));
    let _ = app.update(Message::ProductsLoaded(Ok(synthetic_products(120))));
    let _ = app.update(Message::UsersLoaded(Ok(synthetic_users(80))));

    let huge = "x".repeat(8192);
    let adversarial_queries = [
        "",
        "   ",
        "Solstice",
        "Компания",
        "ghbdtn", // EN->RU keyboard layout test
        "🔥🚀💀",
        "((([[[.*+?^${}|\\",
        "' OR 1=1 -- <script>alert(1)</script>",
        huge.as_str(),
    ];

    for q in adversarial_queries {
        let s = q.to_string();
        let _ = app.update(Message::OrdersSearchChanged(s.clone()));
        let _ = app.update(Message::ClientsSearchChanged(s.clone()));
        let _ = app.update(Message::ProductsSearchChanged(s.clone()));
        let _ = app.update(Message::UsersSearchChanged(s.clone()));
        let _ = app.update(Message::PaymentsSearchChanged(s.clone()));
        let _ = app.update(Message::TasksSearchChanged(s.clone()));
        let _ = app.update(Message::LeadSearchChanged(s.clone()));
        let _ = app.update(Message::CompaniesSearchChanged(s.clone()));
        let _ = app.update(Message::DocumentsSearchChanged(s.clone()));
        let _ = app.update(Message::AuditSearchChanged(s.clone()));
        let _ = app.update(Message::ChatSearchChanged(s.clone()));
        let _ = app.update(Message::SettingsSearchChanged(s.clone()));
        let _ = app.update(Message::GlobalSearchChanged(s));

        for &page in &[Page::Deals, Page::Clients, Page::Products, Page::Users, Page::Appearance] {
            let _ = app.update(Message::Navigate(page));
            drop(app.view(main_id));
        }
    }
}

#[test]
fn stress_network_drop_offline_recovery_and_session_expiry() {
    let (mut app, main_id) = build_test_app(true);
    let mut t = app.now;

    // Open a modal while online, then violently drop the network
    let _ = app.update(Message::Navigate(Page::Users));
    let _ = app.update(Message::UsersOpenCreate);
    let _ = app.update(Message::NetworkConnectivityChanged(false));
    let _ = app.update(Message::SessionEvent(SessionEvent::Unreachable));
    assert!(app.authenticated, "network drop must not immediately log user out");

    // Simulate user interacting with UI while completely offline
    for &page in &[Page::Dashboard, Page::Deals, Page::Chats, Page::Tasks] {
        t += Duration::from_millis(50);
        let _ = app.update(Message::Navigate(page));
        let _ = app.update(Message::Tick(t));
        drop(app.view(main_id));
    }

    // Network comes back -> sync offline queue completes
    let _ = app.update(Message::NetworkConnectivityChanged(true));
    let _ = app.update(Message::SyncOfflineQueue);
    let _ = app.update(Message::OfflineQueueSynced(0));
    drop(app.view(main_id));

    // Server reports 401 Session Expired -> must cleanly return to login screen
    let _ = app.update(Message::SessionEvent(SessionEvent::Expired));
    assert!(!app.authenticated, "SessionEvent::Expired must clear authentication");
    t += Duration::from_millis(600);
    let _ = app.update(Message::Tick(t));
    drop(app.view(main_id));
}

#[test]
fn stress_modals_toasts_and_escape_spam() {
    let (mut app, main_id) = build_test_app(true);
    let mut t = app.now;

    // Open every CRUD modal, render, and close via Escape
    let modal_openers = [
        (Page::Users, Message::UsersOpenCreate),
        (Page::Tasks, Message::TasksOpenCreate),
        (Page::Payments, Message::PaymentOpenCreate),
        (Page::Products, Message::ProductOpenCreate),
        (Page::Companies, Message::CompanyOpenCreate),
        (Page::Clients, Message::ClientOpenCreate),
        (Page::Leads, Message::LeadOpenCreate),
        (Page::Quotes, Message::QuoteOpenCreate),
        (Page::Deals, Message::OrdersOpenCreateView),
    ];

    for (page, msg) in modal_openers {
        let _ = app.update(Message::Navigate(page));
        let _ = app.update(msg);
        drop(app.view(main_id));
        let _ = app.update(Message::Escape);
        t += Duration::from_millis(32);
        let _ = app.update(Message::Tick(t));
        drop(app.view(main_id));
    }

    // Flood 200 live toasts and spam Escape 50 times
    for i in 0..200 {
        app.shell.notifications.push_toast(
            Some(format!("Stress #{i}")),
            format!("Stress toast body #{i}"),
            if i % 3 == 0 {
                ToastTone::Warning
            } else {
                ToastTone::Info
            },
            Some(Duration::from_secs(3)),
            None,
            String::new(),
            t,
        );
        t += Duration::from_millis(10);
    }
    for _ in 0..50 {
        let _ = app.update(Message::Escape);
    }
    t += Duration::from_secs(10);
    let _ = app.update(Message::Tick(t));
    drop(app.view(main_id));
}

#[test]
fn stress_animations_mascot_and_all_seasonal_themes_1000_ticks() {
    // Test unauthenticated Login + Mascot across all 11 seasons and 500 animation ticks
    let (mut login_app, login_id) = build_test_app(false);
    let mut t = login_app.now;

    for season in Season::ALL {
        let _ = login_app.update(Message::SettingsSetSeasonMode(SeasonMode::Fixed(season)));
        for step in 0..40 {
            t += if step % 10 == 0 {
                Duration::ZERO
            } else if step == 39 {
                Duration::from_secs(30)
            } else {
                Duration::from_millis(16)
            };
            let _ = login_app.update(Message::Tick(t));
        }
        drop(login_app.view(login_id));
    }

    // Test authenticated Dashboard across 500 animation ticks (including huge dt jumps)
    let (mut app, main_id) = build_test_app(true);
    let mut t2 = app.now;
    for step in 0..500 {
        t2 += if step % 50 == 0 {
            Duration::from_secs(60)
        } else {
            Duration::from_millis(16)
        };
        let _ = app.update(Message::Tick(t2));
    }
    drop(app.view(main_id));

    // Restore neutral season state
    let _ = app.update(Message::SettingsSetSeasonMode(SeasonMode::Off));
}
