# Changelog

All notable changes to **Corevia Client** are automatically documented in this file on every release.

## [v1.1.0-beta] — 2026-12-26

### ✨ New Features
- **UI:** Unify Dynamic Island live toasts, Spotlight keyboard nav, shimmer skeletons, and vector empty states ([`711c124`](https://github.com/skirazavr/Corevia_Client/commit/711c124c552669eeac64e15655e1d02551574c48))
- **Notifications:** Add Dynamic Island live activity spinner morphing for reports ([`a0fe436`](https://github.com/skirazavr/Corevia_Client/commit/a0fe43643323113990c92adbba9a2cb340f9f16c))
- **UI:** Add GPU progressive blur scroll edges ([`a70218f`](https://github.com/skirazavr/Corevia_Client/commit/a70218fdcbc582be01935fa618e02f02124004d4))
- **UI:** Animate smooth 420ms cross-fade across all seasonal theme switches and on/off toggles ([`40e3ca9`](https://github.com/skirazavr/Corevia_Client/commit/40e3ca92a67bcf834d3fda96b5ad885c956d35b7))
- **Gui,api:** Convert Settings to full multi-tab page with GitHub auto-updater and self-installer ([`b0e6206`](https://github.com/skirazavr/Corevia_Client/commit/b0e620678c95d58d0c2428ae68ccc67eb9308e07))
- **Core,api,gui:** Add HTTP retry, WS heartbeat, LRU cache, secret zeroize, 0% GPU minimize, parallel splash, and diagnostics ([`8fcb2f9`](https://github.com/skirazavr/Corevia_Client/commit/8fcb2f9124c25d7308d255c157009123af2801f8))
- **Gpu:** Add SDF frosted popovers, live WGSL aurora backdrop, cryoglyph per-pixel gradient text, card spotlight & GPU bloom garland ([`d807707`](https://github.com/skirazavr/Corevia_Client/commit/d8077070601ec2d5c05c16a4502598ab57fa4a02))
- **UI:** Add GPU Dual Kawase Blur modal patch, titlebar branding, seasonal graphite tint, aligned gradient headers & empty-state wrap fix ([`ec2a551`](https://github.com/skirazavr/Corevia_Client/commit/ec2a5519bef7b0cfc11a1a60dca9e8d2e4ccc3d7))
- **UI:** Add full Page::Appearance workspace page & dynamic seasonal accent palette ([`b002f97`](https://github.com/skirazavr/Corevia_Client/commit/b002f972713df2dec8f975c8e9b63ad79044af2a))
- **UI:** Add 8 calendar-aware seasonal themes with fox outfits, ambient overlay & garland ([`5bee2cb`](https://github.com/skirazavr/Corevia_Client/commit/5bee2cb938dd1c24a20d0b287c29a53e7c150a34))
- **Ui,ai:** Add inline status, bulk actions, filter presets, AI templates, mentions, telemetry, and dynamic reasoning effort ([`47fe03c`](https://github.com/skirazavr/Corevia_Client/commit/47fe03ce357943f93ee98bce9274ff583dfe0935))
- **Tasks:** Add interactive monthly calendar view with day deadline dots and filtering ([`ee14062`](https://github.com/skirazavr/Corevia_Client/commit/ee140629c4eb787e609bc1b0ecd5cbfbc86c86db))
- **Auth,profile:** Add native Windows WebAuthn / FIDO2 passkeys (Windows Hello & YubiKey) ([`0526276`](https://github.com/skirazavr/Corevia_Client/commit/052627679f01a25a42c416dd5022c12e44f2edfa))
- **Profile:** Render scannable TOTP QR code during 2FA setup ([`fd6e83e`](https://github.com/skirazavr/Corevia_Client/commit/fd6e83ea7836b933eb3fb0db0507ab42be4e963f))
- **UI:** Add template studio, killer UX/security features, new app icons, and reworked fox mascot ([`b2f7ed2`](https://github.com/skirazavr/Corevia_Client/commit/b2f7ed2f26c163945ce83a2c88ec3fd54ac11c59))
- **Avalonia:** Stage 1 1-to-1 Avalonia 12 (.NET 11) client with GPU composition animations, CVP loader, Splash, Login, Sidebar, and Dashboard ([`4b67216`](https://github.com/skirazavr/Corevia_Client/commit/4b6721624438b5f1e4160549b6b5fd23fa114f40))
- **UI:** Integrate iced_anim with Apple SwiftUI spring physics for macOS-native animations ([`c618c85`](https://github.com/skirazavr/Corevia_Client/commit/c618c85c3aae99836993caa1089f10b93718c8bc))
- **UI:** Match macOS AppKit/SwiftUI animations (anchored dissolve pages, top-down sheet modals, snappy disclosure groups) ([`0e7fc2f`](https://github.com/skirazavr/Corevia_Client/commit/0e7fc2f0fe65c846e8fe815a4120efbb29bbd4c1))
- **UI:** Unify seamless page transitions, add distinct modal pop and in-page tab glide, and center refresh spinner ([`7f4d55e`](https://github.com/skirazavr/Corevia_Client/commit/7f4d55ee173032fbfe7052516312c8504ca61f9e))
- **UI:** Redesign full-height docked sidebar with collapsible groups, vector icons, and pure-vector Render-2 fox icon ([`30484e0`](https://github.com/skirazavr/Corevia_Client/commit/30484e08c7506e5b912469fd0c06a74a245c4fb5))
- **Theme:** Switch typography to Merriweather with full regular and italic weights ([`61f2b87`](https://github.com/skirazavr/Corevia_Client/commit/61f2b87c1b7b94dd30d236ded5fe45becd75fb29))
- **Build:** Replace external DLLs with compressed .cvp packages and instant parallel font preload ([`8e1192f`](https://github.com/skirazavr/Corevia_Client/commit/8e1192f4b91d33a462eb908fd6b922dd7ba229a6))
- **UI:** Add Corevia brand wordmark and instant async splash loader ([`a628e9c`](https://github.com/skirazavr/Corevia_Client/commit/a628e9c8590f2bfe5f4f13b612992fdfd9ddedae))
- **Theme:** Replace Source Serif 4 with macOS SF Pro Text including full italic weights ([`2ab005e`](https://github.com/skirazavr/Corevia_Client/commit/2ab005ee451141db3cb1cf62f662e182133a46ce))
- **Gpui:** Add 1-to-1 animated splash screen, FoxMascot, vector icons, shadows, and notifications card ([`3c8729a`](https://github.com/skirazavr/Corevia_Client/commit/3c8729a9c470a78927c581477a7118253a95732e))
- **Gpui:** 1-to-1 visual port of frameless titlebar, backdrop, login, floating sidebar, and dashboard ([`e4f8bd2`](https://github.com/skirazavr/Corevia_Client/commit/e4f8bd2c28db99ad45771a74ce7b5eeb2fe06d5c))
- **Gpui:** Implement Stage 1 1-to-1 Login, Shell, Theme, TextInput, and Live Dashboard ([`678fa03`](https://github.com/skirazavr/Corevia_Client/commit/678fa033e5f6aa0c834d40a5057bc337e73df220))
- **UI:** Add experimental GPUI frontend with Settings toggle and clean app restart ([`0806d21`](https://github.com/skirazavr/Corevia_Client/commit/0806d21ef24499d6a4f5d7a79a687a6751ae0499))
- **UI:** Add Kanban Drag & Drop for tasks and leads ([`4cdc0f7`](https://github.com/skirazavr/Corevia_Client/commit/4cdc0f741285e523ee196c49f0f252f7399314bf))
- **UI:** Add native macOS NSStatusBar menu bar tray icon and NSMenu ([`a61c115`](https://github.com/skirazavr/Corevia_Client/commit/a61c115283ab6a12519ddb8ccd1db59cf5bf3702))
- **UI:** Add OS-native system tray, deep-link notifications, 1-click document open, Ctrl+K quick actions, and task bulk actions ([`10ad42c`](https://github.com/skirazavr/Corevia_Client/commit/10ad42cd6d0eb384a73f882196babe41e53aae1b))
- **UI:** Add QR verification revoke action in documents and deal details ([`b24bf1a`](https://github.com/skirazavr/Corevia_Client/commit/b24bf1aca11a4edb39f9e17e2b967ad4f20ecb9a))

### 🎨 UI & Localization
- **Settings:** Use ContentFit::Cover and rounded clip for seasonal cards to prevent aspect distortion ([`1c9d56c`](https://github.com/skirazavr/Corevia_Client/commit/1c9d56c62e6a5caa5210b2613d92f1b867cd0be7))
- **Layout:** Remove fixed max_width caps so settings and customization cards expand smoothly with navbar ([`9772151`](https://github.com/skirazavr/Corevia_Client/commit/9772151564aaedb9b077daf9ddebf3bfae9ebf84))
- **Settings:** Redesign Updates page in iOS/macOS style with animated status and changelog ([`a1ef765`](https://github.com/skirazavr/Corevia_Client/commit/a1ef765c55734ee8903a88d197274225b47b15e9))
- **Splash:** Redesign startup splash as theme-reactive Orbital Ring with 4-stage loading pipeline ([`c5f9251`](https://github.com/skirazavr/Corevia_Client/commit/c5f9251a6a50c1897b60d5147918c0014f39c604))
- **Shell:** Redesign back-to-top button with circular scroll ring and fix empty state i18n ([`9884cb8`](https://github.com/skirazavr/Corevia_Client/commit/9884cb823bc2be8f8393d178f47df90255ce902f))
- **Nav,customization:** Remove active vertical stripes everywhere and match Customization split layout to Settings ([`8554fa0`](https://github.com/skirazavr/Corevia_Client/commit/8554fa096a0633a4558081f98795afe9d08c0ab8))
- **Cards:** Roll out native macOS 10px cards, dot statuses, vector icon buttons, and animated circle task checkboxes ([`0e54a7a`](https://github.com/skirazavr/Corevia_Client/commit/0e54a7a06bea6295f53570f118c4c35a8b017576))
- **Settings:** Remove redundant Settings/Section breadcrumb above section title ([`8d18910`](https://github.com/skirazavr/Corevia_Client/commit/8d18910a686e5602b5881e709c3584d858800a3a))
- **Settings:** Seamless frosted rail cap, colored icons, and unified Variant 2 redesign for all tabs ([`47a913a`](https://github.com/skirazavr/Corevia_Client/commit/47a913a82191a7d6e4849227cca79fb512a48822))
- **Settings:** Add top-layer seasonal selection ring/check and minimalist sidebar icons ([`8e5835b`](https://github.com/skirazavr/Corevia_Client/commit/8e5835b897cde06c4819b898cae3e03fe4ab5e46))
- **Settings:** Add illustrated seasonal artwork cards and fix Auto theme preview rounded corners ([`88b9759`](https://github.com/skirazavr/Corevia_Client/commit/88b9759cc3a6ab01ed0f5fe5e3eec72091361797))
- **Settings:** Redesign Settings page with frosted vertical sidebar, visual theme/season cards, and pill switches ([`b925a4a`](https://github.com/skirazavr/Corevia_Client/commit/b925a4ae7b23d0d29d2f281ffb3aeee6b32dbb7a))
- **UI:** Refine toast close button to frameless circle, round emblem, and clear garland ([`db572c0`](https://github.com/skirazavr/Corevia_Client/commit/db572c0744da57afaae29321fb06863b1ccddd22))
- **UI:** Auto-tint all neutral charcoal surfaces and redesign Dynamic Island frosted toasts ([`365d185`](https://github.com/skirazavr/Corevia_Client/commit/365d185e9f13de84fc407aa1694ed9ee3dca25bc))
- **UI:** Remove AI settings from AI page, blur lock/hotkeys overlays, theme dropdowns, align filters, and redesign frosted toasts ([`b231863`](https://github.com/skirazavr/Corevia_Client/commit/b231863a20136eaa90f8164c85394affbbe55c0c))
- **UI:** Add GPU text shimmer, card specular rim, Mailbox vsync, click ripple, sidebar tooltips, and smooth wheel ([`37709c6`](https://github.com/skirazavr/Corevia_Client/commit/37709c6d744eb6d541629233c459c92aa7ffdb94))
- **UI:** Center title bar app icon in 62px rail and refine sidebar toggle ([`ce5e04a`](https://github.com/skirazavr/Corevia_Client/commit/ce5e04a08229c8e0b7508eaf816cbf6eed119c27))
- **UI:** Add collapsible sidebar rail, frosted layer fix, and staggered page entrances ([`4bdcc45`](https://github.com/skirazavr/Corevia_Client/commit/4bdcc455e7032b6b52ddd8f1048cc9c83c479cee))
- **UI:** Frost sidebar cap and popovers, align all 20 page headers to 24px ([`f6d5147`](https://github.com/skirazavr/Corevia_Client/commit/f6d514784dd5014281f6a08faf9127c8ea724808))
- **UI:** Add frosted glass sidebar, unify appearance cards, and theme button hovers ([`8e7ee42`](https://github.com/skirazavr/Corevia_Client/commit/8e7ee42a7d3a7c0eab67966fc2ca554b9cbf394c))
- **List view:** Replace diamond glyph in empty states with vector inbox & sparkle icon ([`155e478`](https://github.com/skirazavr/Corevia_Client/commit/155e478e7aa419008f502b0394cd4249ca906836))
- **Settings:** Move Appearance settings into spacious 2-column scrollable modal ([`a7b4590`](https://github.com/skirazavr/Corevia_Client/commit/a7b45901d3329112ab7770894697eabef3afecf1))
- **Seasonal:** Add rich_text gradient typography, remove top hairline, fix garland z-order/clearance & redesign settings card ([`a53f49c`](https://github.com/skirazavr/Corevia_Client/commit/a53f49cba8303325a37aebdca2464283917a2ec6))
- **Seasonal:** Complete client port with seasonal typography, backdrop wash, card rims, splash overlay & richer garland ([`22ec21c`](https://github.com/skirazavr/Corevia_Client/commit/22ec21c819511758fe96adf43e5ae298f8ba0d25))
- **Dashboard:** Center AI Digest button content and use dark ink on accent in dark theme ([`69bf317`](https://github.com/skirazavr/Corevia_Client/commit/69bf31783d1d9d9050260a92f038c13a4ad000ca))
- **Dashboard:** Add Sparkles icon to AI Digest button and staggered per-element entrance animations ([`3d33da9`](https://github.com/skirazavr/Corevia_Client/commit/3d33da9b466c7fd2c45bf15d5e7d3bddd8ccec37))
- **Login,dashboard:** Add fingerprint passkey glyph and redesign Dashboard into executive command center ([`80e8171`](https://github.com/skirazavr/Corevia_Client/commit/80e8171b7c7c45feba87c7768ce1d29dcb3983bd))
- **Login:** Polish passkey sign-in button with key glyph and concise label ([`3b2500f`](https://github.com/skirazavr/Corevia_Client/commit/3b2500f9d7570c9b84963f845a713e473929e4be))
- **UI:** Add skeletons, KPI sparklines, donut hover tooltips, colored avatars, compact mode, filter reset chips, and quick-view drawer ([`36080ea`](https://github.com/skirazavr/Corevia_Client/commit/36080eaf4d87b0702ce80c802fcbb03477532d9b))

### 🐛 Bug Fixes
- **API:** Eliminate GitHub 403 rate limit in update checker via web redirect and expanded_assets fallback ([`19e777a`](https://github.com/skirazavr/Corevia_Client/commit/19e777a203c20561ea911b4ba6a4d424598129e9))
- **UI:** Offset settings and customization scrollbars below title bar ([`34e6257`](https://github.com/skirazavr/Corevia_Client/commit/34e6257a9e40bfd5d10527d435b4ac2749574f11))
- **UI:** Remove flat mist box seam and switch scroll blur to 20-tap Vogel disk ([`68c2503`](https://github.com/skirazavr/Corevia_Client/commit/68c2503762a527cab61d43123ed25b68d59826ef))
- **Windows:** Register DisplayName=Corevia for AppUserModelID in HKCU so Windows toasts show Corevia ([`e57c534`](https://github.com/skirazavr/Corevia_Client/commit/e57c534d2ea1cafc6d6a6617f3d15079d40204a8))
- **UI:** Render main sidebar and Settings rail full-height from y=0 to eliminate top cap seams and darker corner ([`18f5f20`](https://github.com/skirazavr/Corevia_Client/commit/18f5f20ca71583aa03907dd8fc93302054e1c2a1))
- **Settings:** Synchronize Settings top cap fade with page_transition alpha ([`93c5ce1`](https://github.com/skirazavr/Corevia_Client/commit/93c5ce15fe00738496927551ac84ef29177f1d58))
- **Settings:** Flush Settings sub-sidebar edge-to-edge without gaps and remove bottom footer ([`2322e8c`](https://github.com/skirazavr/Corevia_Client/commit/2322e8c7cac4ed16f1b5c4b880515b43aaeb69cc))
- **Localization:** Add missing Settings page localization keys ([`c7ff3fa`](https://github.com/skirazavr/Corevia_Client/commit/c7ff3fa3a7d67b5199b043c764202eb919b63834))
- **UI:** Prevent Windows debug stack overflow by boxing UpdateInfo and setting 8 MiB stack ([`dd014c9`](https://github.com/skirazavr/Corevia_Client/commit/dd014c9f370e710a995e0ec14381a0d7e98c415c))
- **UI:** Block pointer pass-through under popovers and modal dialogs ([`c9e0562`](https://github.com/skirazavr/Corevia_Client/commit/c9e05624ac690c65069286f89bd2d12eb2ce0814))
- **Controls:** Fix zero-height collapse of popover_overlay caused by Fill shader as Stack base ([`5dbe75d`](https://github.com/skirazavr/Corevia_Client/commit/5dbe75d676d17888f13a3b4bb5337d5a0673ae35))
- **Gpu:** Expose cryoglyph params uniform to FRAGMENT stage for gradient text ([`676f99f`](https://github.com/skirazavr/Corevia_Client/commit/676f99f7e2a74756c77b2077ac013740f9a0777f))
- **Gui,i18n:** Prevent stack overflow in AI Digest/quick actions, remove button arrows, and add shell.reports key ([`0d18071`](https://github.com/skirazavr/Corevia_Client/commit/0d18071559e7fa9b5bd1fe30c374cb2c9d57d10c))
- **Gui,api:** Sanitize GraphQL errors, fix scrim layering, scheduler cards, and i18n ([`8392e43`](https://github.com/skirazavr/Corevia_Client/commit/8392e4315882e93cd75878bf384d0e252e56ec59))
- **UI:** Prevent blank-page fade-out on refresh/subtabs and use continuous cross-dissolve ([`08c6be9`](https://github.com/skirazavr/Corevia_Client/commit/08c6be98e18c5198006262c81156478c42c226b9))
- **UI:** Use zero-initial-velocity EaseInOutCubic 450ms cross-dissolve for page transitions ([`9f219a5`](https://github.com/skirazavr/Corevia_Client/commit/9f219a53c8a3d76f2666a2df65308be4819e0d90))
- **UI:** Fix stale-dt page transition snap and add directional macOS cross-fade ([`79375c6`](https://github.com/skirazavr/Corevia_Client/commit/79375c61c38cfb1719716b67c363bb07c9fae176))
- **Avalonia:** Add StrokeIcon, apply theme.cvp warm charcoal palette, fix titlebar chrome overlap, switch dashboard to GraphQL ([`d38f729`](https://github.com/skirazavr/Corevia_Client/commit/d38f729b967eae26052463f116d4f121aee00ed4))
- **Avalonia:** Fix numeric id JSON deserialization and achieve 1-to-1 Splash, Login, FoxMascot, Backdrop, and Sidebar parity ([`0890433`](https://github.com/skirazavr/Corevia_Client/commit/089043323b80ec30a82c3f5030314c1e7d49cc55))
- **UI:** Remove layout-reflowing animations and double-page ghosting for crisp 60 FPS transitions ([`92745bd`](https://github.com/skirazavr/Corevia_Client/commit/92745bdc415f5db6508174880b21cbe2c37b7529))
- **UI:** Refine all scrollbars to reveal-on-hover edge-hugging style ([`6d1a107`](https://github.com/skirazavr/Corevia_Client/commit/6d1a1076727ff8b56fdea38cef2fe2f623dd57a2))
- **UI:** Polish docked sidebar alignment, seamless titlebar cap, and smooth clipped accordion animations ([`aaa2d1b`](https://github.com/skirazavr/Corevia_Client/commit/aaa2d1b5fae57305595875f3bca9bb42a98c89e7))
- **UI:** Eliminate refresh flickering, add spinner to refresh buttons, and align CSV import with Excel export ([`b542daf`](https://github.com/skirazavr/Corevia_Client/commit/b542daf40c01012c9db6b1daa009427bdf263ed6))
- **UI:** Remove Mica/Acrylic backdrop and make taskbar notification dot smooth and adaptive ([`56e9a96`](https://github.com/skirazavr/Corevia_Client/commit/56e9a969ca0e3281f0585a370084edeb393b6ac7))
- **UI:** Remove duplicate icon and workspace subtitle from sidebar header ([`d632f59`](https://github.com/skirazavr/Corevia_Client/commit/d632f59dd20a4cd0b859e1e393d8f4e825690400))
- **UI:** Smooth HiDPI Windows 11 taskbar badge with count and refine SF Pro Display typography ([`9a1e38c`](https://github.com/skirazavr/Corevia_Client/commit/9a1e38c566827c2213d6f812554dbdd400b8cf6a))
- **Gpui:** Await open_window Task and handle window-closed quit cleanly ([`9177085`](https://github.com/skirazavr/Corevia_Client/commit/91770859d1ea22cfa80c0d071bf956af4a0adef6))
- **Gpui:** Use direct platform crates without windows-manifest to resolve CVT1100 link conflict ([`701f483`](https://github.com/skirazavr/Corevia_Client/commit/701f4837fbdf98d6b72acf77de56c7cfd69c3700))
- **AI Assistant:** Localize queryCrmDatabase tool name and sanitize action pill errors ([`f2c153a`](https://github.com/skirazavr/Corevia_Client/commit/f2c153a3d41535d8d4734a57e8e58286b41ee8b1))
- **UI:** Fix document verification link visibility and deal create right-side layout ([`5613294`](https://github.com/skirazavr/Corevia_Client/commit/5613294237e2a4ade4cf79b3f636bd4cef8b58f1))

### 🔒 Security
- **Tooling:** Add Windows Authenticode code signing support for dist builds ([`ee116b4`](https://github.com/skirazavr/Corevia_Client/commit/ee116b4ab2c2cd262dbbbaf4bc5cf48714299779))
- **Client:** Add DLL search hardening, anti-debug check, and build provenance hash ([`40c8825`](https://github.com/skirazavr/Corevia_Client/commit/40c88259d1acac81334db03ebd45203e3f486f13))

### ⚡ Performance & Refactoring
- **Assets:** Migrate binary asset container format to CDF1 ([`5d08be1`](https://github.com/skirazavr/Corevia_Client/commit/5d08be1528ab1532503eb68f165790d8c89b6d2f))
- **Settings:** Remove redundant Kawase passes, pre-decode season RGBA, animate tab switches, tighten breadcrumb ([`d0f6686`](https://github.com/skirazavr/Corevia_Client/commit/d0f668637dd1d723b961b95d526c9080085bad60))
- **UI:** Unify 400ms EaseInOutCubic card transitions and remove dead animation code ([`0e752cc`](https://github.com/skirazavr/Corevia_Client/commit/0e752cc67e385eba1e4021a3a0326ca657695c9e))
- **UI:** Replace vertical page slide with modern optical cross-dissolve ([`008ebfb`](https://github.com/skirazavr/Corevia_Client/commit/008ebfb22f422833bc93560abbe8021010db04d0))
- **UI:** Remove avalonia prototype and retune Iced animations for smooth, gentle transitions ([`37ab00c`](https://github.com/skirazavr/Corevia_Client/commit/37ab00cbde0d366b6ea852d3c526dca9c8def181))
- Remove GPUI and macOS code, target Windows 11 with Iced only ([`50b8158`](https://github.com/skirazavr/Corevia_Client/commit/50b8158918af93a4192e57e3a990092dcbeabfd9))

### 📦 Maintenance & Docs
- **License:** Switch to Corevia Source-Available License (personal use, no resale or redistribution) ([`6574cfb`](https://github.com/skirazavr/Corevia_Client/commit/6574cfbaf3c3531ffb30ad8b6a3728c7219533fe))
- Remove local drive letter from AGENTS.md ([`60b6128`](https://github.com/skirazavr/Corevia_Client/commit/60b612859cdb74645c2660776d1e87a7bc36f414))
- **Readme:** Animate 16:9 SVG hero banners with CSS keyframes ([`71f8a20`](https://github.com/skirazavr/Corevia_Client/commit/71f8a20d0d9578d7f88180259c0a9a08c201e06c))
- **Readme:** Remove background grid lines from SVG banners ([`8e1ac6e`](https://github.com/skirazavr/Corevia_Client/commit/8e1ac6e495285c89ead9e87180bd45d794f03aed))
- **Readme:** Redesign 16:9 SVG hero banners with vector fox mascot and RGB aurora ([`e6dab73`](https://github.com/skirazavr/Corevia_Client/commit/e6dab73d3de62b960bf4213434008098e728c636))
- **Readme:** Replace icon header with full-body fox mascot hero for dark and light themes ([`57555e0`](https://github.com/skirazavr/Corevia_Client/commit/57555e0afcb88666f6f120ea2a4d29ae2b505fa8))
- **Dependencies:** Bump chrono from 0.4.45 to 0.4.46 (#10) ([`898cb3f`](https://github.com/skirazavr/Corevia_Client/commit/898cb3fec594a36f8a5066ea1f8e101fa83cc876))
- **Dependencies:** Bump tokio from 1.54.1 to 1.54.2 (#11) ([`536ee0a`](https://github.com/skirazavr/Corevia_Client/commit/536ee0aec6203e3adb9ba53eed33461935a48f86))
- Load i18n, assets, and theme strictly from external DLLs ([`b115b15`](https://github.com/skirazavr/Corevia_Client/commit/b115b155e1efbe442d74987cacfacf545868e4da))
- **Dependencies:** Bump serde from 1.0.229 to 1.0.230 (#9) ([`82e12c1`](https://github.com/skirazavr/Corevia_Client/commit/82e12c1c7221de90fd0beb8ca943a1fbcfcae051))
- **Dependencies:** Bump serde_json from 1.0.154 to 1.0.157 (#8) ([`8c8c61e`](https://github.com/skirazavr/Corevia_Client/commit/8c8c61ea32d1f22cbf4133741938dbfbdf939934))
- **Dependencies:** Bump rustls from 0.23.46 to 0.23.48 (#7) ([`8372d57`](https://github.com/skirazavr/Corevia_Client/commit/8372d572ca55ddc53ef202449b7d3cc31801f8e8))
- **Dependencies:** Bump actions/upload-artifact from 4 to 7 (#4) ([`182ce19`](https://github.com/skirazavr/Corevia_Client/commit/182ce191cf5eade092247bd4fa3a7375cb997022))
- **Dependencies:** Bump softprops/action-gh-release from 2 to 3 (#3) ([`634ac9b`](https://github.com/skirazavr/Corevia_Client/commit/634ac9b09617e16a740cb195a243e3c04f267c7d))
- **Dependencies:** Bump actions/download-artifact from 4 to 8 (#2) ([`f5761ee`](https://github.com/skirazavr/Corevia_Client/commit/f5761ee724582c51bdfbb72016ef15840a89c980))

**Full Changelog:** [`v1.0.4...v1.1.0-beta`](https://github.com/skirazavr/Corevia_Client/compare/v1.0.4...v1.1.0-beta)

## [v1.0.4] — 2026-12-14

### ✨ New Features
- **UI:** Extract assets and theme into SHA-256 verified external libraries and switch font to Source Serif 4 ([`4817443`](https://github.com/skirazavr/Corevia_Client/commit/481744341becd1d4f02500cf78814615a22e0c13))
- **Core,api:** Add offline mutation queue and proprietary platform API endpoints ([`c43d2b4`](https://github.com/skirazavr/Corevia_Client/commit/c43d2b452198919d63a6674c6c4bb7e54d7a6bdd))

### 🎨 UI & Localization
- **Gui,i18n:** Refine native window backdrop, splash, and localization ([`5aab6f0`](https://github.com/skirazavr/Corevia_Client/commit/5aab6f0c48906e6e4f9110e6eab3724c810e712b))

### 🐛 Bug Fixes
- **UI:** Strip Win32 caption buttons from borderless splash window ([`f3279af`](https://github.com/skirazavr/Corevia_Client/commit/f3279afb4bf8ceedb2016b2fc233398e3cf837d1))
- **API:** Switch rustls provider to aws-lc-rs to eliminate deprecation warning ([`1fb1c08`](https://github.com/skirazavr/Corevia_Client/commit/1fb1c08effaa1f7ed9542ba18f712e58bdb3284a))
- **UI:** Localize filter pills and AI reply desktop notification title ([`50d7eca`](https://github.com/skirazavr/Corevia_Client/commit/50d7ecaff2dc84dfff4dc797a8a0bb2e13a3dc1a))

### ⚡ Performance & Refactoring
- **Stress:** Deduplicate record_ok and record_err in metrics ([`b32cde4`](https://github.com/skirazavr/Corevia_Client/commit/b32cde4c99fb3a17fa6b4ee49cb9835046db19f3))
- **Stress:** Deduplicate scroll rail, box, and selectable button styles ([`9d8c014`](https://github.com/skirazavr/Corevia_Client/commit/9d8c01499f65fe79c4d66f693aaa052ae8cfdd2d))
- **UI:** Deduplicate glass opacity and danger hover color ([`5f0a745`](https://github.com/skirazavr/Corevia_Client/commit/5f0a74526d3f001c4e1a86b7504be629aae4c049))

**Full Changelog:** [`v1.0.3...v1.0.4`](https://github.com/skirazavr/Corevia_Client/compare/v1.0.3...v1.0.4)

## [v1.0.3] — 2026-12-02

### ✨ New Features
- **Currency:** Make MANUAL rate mode adaptive with highlighted editor, auto base sync, and rate deletion ([`af1c6bf`](https://github.com/skirazavr/Corevia_Client/commit/af1c6bf2e7fbaafb48f2e6474b41815b3963dadc))
- **Users,gui,i18n:** Add custom RBAC role picker on user creation and help tooltips across all new sections ([`ed5a64c`](https://github.com/skirazavr/Corevia_Client/commit/ed5a64c670d11b3e53796bd9401af9b1eaeb8efc))
- **Gui,i18n:** Add order revisions/attachments, RAG/OIDC/templates, inventory/currency/calendar tabs, Kanban, bulk actions, and live sync ([`89d042c`](https://github.com/skirazavr/Corevia_Client/commit/89d042cb80f2589eb2cc1aa8f1719b8ac5e5c035))
- **Core,api:** Add inventory, multi-currency, calendar, portal, RAG, template, and cache APIs ([`c25f65f`](https://github.com/skirazavr/Corevia_Client/commit/c25f65fbfa0b4d2327dacbee1a22f81cff5e84a0))
- **UI:** Add per-user toggleable help tooltips across all views and animated Appearance subview ([`517a65a`](https://github.com/skirazavr/Corevia_Client/commit/517a65ad7c254129ef4079cd82b3a72dbd1a9603))

### 🐛 Bug Fixes
- **Release,macos:** Import Theme unconditionally on macOS and use standard release profile in release workflow ([`2815e3b`](https://github.com/skirazavr/Corevia_Client/commit/2815e3b9ca6fc0d31b9f718d7feb749e7bf3d761))
- **Currency:** Persist selected base currency and rate source before syncing rates ([`eb8cad6`](https://github.com/skirazavr/Corevia_Client/commit/eb8cad6f24075f01790b5dff829aa2afc55fe7b5))

### ⚡ Performance & Refactoring
- **UI:** Extract shared attachments, revisions, pill_toggle, segmented_toggle_button, and bordered_button_style helpers ([`a2e8a97`](https://github.com/skirazavr/Corevia_Client/commit/a2e8a97e85edb43b0b64ece86ed44cc2caea12b4))

### 📦 Maintenance & Docs
- **Release:** Build Windows/Linux/macOS bundles and publish GitHub Releases with CHANGELOG notes ([`2de5d67`](https://github.com/skirazavr/Corevia_Client/commit/2de5d679ae21e2cb3a3f6cfdb1df143d5aaa6235))
- **API:** Add loopback HTTP contract tests for inventory, currency, calendar, portal, and revisions ([`2d3140b`](https://github.com/skirazavr/Corevia_Client/commit/2d3140b0296c204b81ee1fb6ee3f5a32ee163ea1))

**Full Changelog:** [`v1.0.2...v1.0.3`](https://github.com/skirazavr/Corevia_Client/compare/v1.0.2...v1.0.3)

## [v1.0.2] — 2026-12-02

### ✨ New Features
- **Platform:** Add 2FA TOTP UI on profile/login, OIDC/SSO & RAG status tab, and client attachments ([`1536c83`](https://github.com/skirazavr/Corevia_Client/commit/1536c83d07fff5f603c6d8a3ae4bd873e51c8bdc))
- **Clients:** Add Envers revision history with 1-click restore and RAG client API ([`62f8462`](https://github.com/skirazavr/Corevia_Client/commit/62f8462c15f485f89aae42c88b1330dcbfba4e42))
- **Platform:** Sync attachments, 2FA/OIDC, automation rules, and full EN/RU/BE localization ([`ca00e0e`](https://github.com/skirazavr/Corevia_Client/commit/ca00e0ed3412087c13c22a514b85a4cccceda757))
- **Platform:** Sync custom RBAC roles and template manager UI ([`1fb9fcb`](https://github.com/skirazavr/Corevia_Client/commit/1fb9fcb42c7bb2372f40c6030761e73e893fe27d))
- **Platform:** Sync webhook event catalog and runtime module feature flags ([`bc67102`](https://github.com/skirazavr/Corevia_Client/commit/bc67102e3ddddc4dadd01ff00230ef62677e51e3))

### 🐛 Bug Fixes
- **UI:** Clear custom role and automation draft fields after creation ([`98bda27`](https://github.com/skirazavr/Corevia_Client/commit/98bda271d66e14aa9d094014b16f655e1d15b86d))
- **Scroll:** Reset search scroll to top only when all results fit on screen ([`93c81ee`](https://github.com/skirazavr/Corevia_Client/commit/93c81ee43dbbd0634a9f039943a5158674c3886b))
- **Scroll:** Hide back-to-top button globally when search, filters, or pagination shrink content ([`eae13e2`](https://github.com/skirazavr/Corevia_Client/commit/eae13e25feac2f61bedd8f6754384e0ef7b7decb))
- **Notifications,theme,settings:** Fix unread badge & dismiss pagination, warm terracotta backdrop, and unified minimalist settings icons ([`9f95845`](https://github.com/skirazavr/Corevia_Client/commit/9f9584504b555dbe479b18cc9d960acdd96f5ced))

### ⚡ Performance & Refactoring
- **UI:** Extract shared UI helpers and deduplicate view styles ([`fded571`](https://github.com/skirazavr/Corevia_Client/commit/fded5713448a3b2cb449fecef6d88f0fadfd1a29))
- **UI:** Apply clippy lifetime and style cleanups across views ([`621ea01`](https://github.com/skirazavr/Corevia_Client/commit/621ea01311ba0fc2b3757fe6ca1f5fbd80ab4581))

### 📦 Maintenance & Docs
- **Splash:** Remove vertical divider line between mascot and brand column ([`28b6b4e`](https://github.com/skirazavr/Corevia_Client/commit/28b6b4e66d73322eec5c16368ee3008ac03121db))
- **Scheduler:** Redesign Scheduler view with top action bar, 2x2 bento grid, and unified terracotta cards ([`283a2b8`](https://github.com/skirazavr/Corevia_Client/commit/283a2b8ec66aa6ccd01800aac5f2119f34cea83e))
- **Login:** Redesign colorful warm aurora mascot backdrop matching terracotta palette ([`78fbb24`](https://github.com/skirazavr/Corevia_Client/commit/78fbb24ea7d4a8c0399331fa4dbb1d755875681f))
- **Ui,stress:** Soften danger button crimson to match warm terracotta palette ([`f98b2b8`](https://github.com/skirazavr/Corevia_Client/commit/f98b2b87766d5cd84ff3e95d8462f0d1ee3d6c11))
- **Ui,stress:** Make danger buttons solid crimson with theme-matched text ([`3d17f8d`](https://github.com/skirazavr/Corevia_Client/commit/3d17f8de145e59bcb465d123f6034925dd99732f))
- **Stress:** Switch Corevia Stress Lab UI palette to warm charcoal & terracotta ([`d604320`](https://github.com/skirazavr/Corevia_Client/commit/d604320ec214ff102c258961c7791f496400b035))

**Full Changelog:** [`v1.0.1...v1.0.2`](https://github.com/skirazavr/Corevia_Client/compare/v1.0.1...v1.0.2)

## [v1.0.1] — 2026-12-01

### ✨ New Features
- **Notifications,users:** Wire server-side pagination in notifications popover and users view ([`c02c579`](https://github.com/skirazavr/Corevia_Client/commit/c02c57961c8ca1c5c8ce60e3290735f79f874eab))
- **Ai,mail,portal,payments:** Add multi-provider AI, SMTP mail modal, portal actions, and payments pagination ([`f3076cc`](https://github.com/skirazavr/Corevia_Client/commit/f3076ccff9cd8f510547447cacb9815fb5e319aa))
- **Scheduler:** Add database backup creation and restore UI ([`80b7f8c`](https://github.com/skirazavr/Corevia_Client/commit/80b7f8c09725c25e9a65b16436ae9ef3309038df))
- **Stress:** Add load profiles, Chaos Monkey fault injection, 15 E2E/security checks, and full operation mix ([`816e9ec`](https://github.com/skirazavr/Corevia_Client/commit/816e9ec505784c4cbbc90b4216a1e5e770b813d2))
- **Pagination:** Wire server-side pagination across GUI views, API client, and stress suite ([`d106567`](https://github.com/skirazavr/Corevia_Client/commit/d106567b00a79b7a96c7290df96000589a9b2252))
- **Stress:** Add graphical Corevia Stress Lab crate (Iced 0.14) ([`4642c6e`](https://github.com/skirazavr/Corevia_Client/commit/4642c6ed9bbd1458deb8123c6d45c26cd8e23146))

### 🐛 Bug Fixes
- **Localization:** Localize RabbitMQ queue names, counters, and webhook delivery statuses ([`c455b34`](https://github.com/skirazavr/Corevia_Client/commit/c455b34266a25a25860e68690bbe490a2f1ce25e))

### ⚡ Performance & Refactoring
- **Graphql:** Consolidate annual report, client details, and order refs into composite queries ([`62e696f`](https://github.com/skirazavr/Corevia_Client/commit/62e696f84cfa4daf49d617f9e0ef37e171e35d60))

### 📦 Maintenance & Docs
- **Readme:** Remove non-existent pre-built releases section ([`9902d18`](https://github.com/skirazavr/Corevia_Client/commit/9902d187c89bb172db60ef211c22b5ff0ce5543d))
- **Theme,icons,docs:** Switch app, icons, and SVGs to terracotta and rewrite README ([`04493ac`](https://github.com/skirazavr/Corevia_Client/commit/04493ac892a7269b4cc2134d3e175fb0e8f2e0d5))
- **Dependencies:** Upgrade reqwest from 0.12 to 0.13 ([`b450147`](https://github.com/skirazavr/Corevia_Client/commit/b45014777d46f8544575a41d5d674ec5a5cb0abb))

**Full Changelog:** [`v1.0.0...v1.0.1`](https://github.com/skirazavr/Corevia_Client/compare/v1.0.0...v1.0.1)

## [v1.0.0] — 2026-12-01

### ✨ New Features
- **Webhooks:** Add webhook delivery log, test/retry controls, and RabbitMQ/DLQ monitor ([`fdf16a2`](https://github.com/skirazavr/Corevia_Client/commit/fdf16a28a8e648a247c22b1e04e1f82ae07dc1ce))
- **Desktop:** Add native Drag & Drop, Customization/Trash view, Client AI 360 brief, tags/custom fields, and SHA-256 updater ([`78e0440`](https://github.com/skirazavr/Corevia_Client/commit/78e0440c6ab3c3a3a2fe6cc20093da6f574096a9))
- Initial Corevia CRM/ERP native desktop client release (Rust 2024 / Iced 0.14) ([`1ecfe4a`](https://github.com/skirazavr/Corevia_Client/commit/1ecfe4a0287785fdb245cb89c6bc34c10c324e25))

### 🎨 UI & Localization
- **Localization:** Replace 360° labels with clear names and translate modal error keys ([`bba6f7d`](https://github.com/skirazavr/Corevia_Client/commit/bba6f7d810c76fcdf64954858307dbe6cafd3cc8))
- **Localization:** Localize customization entity/field types and convert ALL-CAPS field captions to Sentence case ([`3e6f028`](https://github.com/skirazavr/Corevia_Client/commit/3e6f028962bd4a00ae2214049710a3169596fb12))

### 🐛 Bug Fixes
- **Profile:** Localize password input placeholders ([`94141d9`](https://github.com/skirazavr/Corevia_Client/commit/94141d9473fc4d1daaca1a04f986fbfb992b916f))
- **Localization:** Fix raw i18n keys in clients/users/payments/markdown/file-dialogs and restore MANAGER/CLIENT/OVERDUE codes ([`43dea6a`](https://github.com/skirazavr/Corevia_Client/commit/43dea6a5af165c47fcd95aec43b58135b9a4b558))
- **Localization:** Replace 32 legacy format placeholders ({}, {var}) with positional {0}..{3} in Russian translations ([`6e63b43`](https://github.com/skirazavr/Corevia_Client/commit/6e63b43509f9c5471a0d7950942941ae5a012e81))

### 📦 Maintenance & Docs
- **CI:** Replace multi-platform release builds with versioned changelog workflow ([`cf44dac`](https://github.com/skirazavr/Corevia_Client/commit/cf44dac3fa6f9165cba4717ab8aef1df8041f57a))
- **Rustdoc:** Add comprehensive Rustdoc across all 95 Rust source files ([`cd467ae`](https://github.com/skirazavr/Corevia_Client/commit/cd467ae9e1816d3d9d008add829eb14ed0b5ab26))
- **Dependencies:** Bump actions/checkout from 4 to 7 ([`9ec41cd`](https://github.com/skirazavr/Corevia_Client/commit/9ec41cdb3af87d54f44eff76e299babeeef4fde1))

## [v0.1.0] — 2026-11-28

### ✨ Features
- feat: initial Corevia CRM/ERP native desktop client release (Rust 2024 / Iced 0.14) (`1ecfe4a`)

