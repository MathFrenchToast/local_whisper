use anyhow::Result;
use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager};
use image::RgbaImage;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    TrayIcon, TrayIconBuilder, TrayIconEvent,
};

pub struct TrayManager {
    _tray_icon: TrayIcon,
    _manager: GlobalHotKeyManager,
    _hotkey: HotKey,
}

impl TrayManager {
    pub fn new(is_active: Arc<Mutex<bool>>, toggle_tx: mpsc::Sender<()>) -> Result<Self> {
        let tray_menu = Menu::new();
        let quit_item = MenuItem::new("Quit", true, None);
        tray_menu.append(&quit_item)?;

        let quit_id = quit_item.id().clone();
        let icon = create_icon(255, 0, 0); // Red for inactive

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(tray_menu))
            .with_tooltip("Local Whisper")
            .with_icon(icon)
            .build()?;

        let manager = GlobalHotKeyManager::new()?;
        let hotkey = HotKey::new(None, global_hotkey::hotkey::Code::F8);
        manager.register(hotkey)?;

        let hotkey_id = hotkey.id();
        let _is_active_clone = Arc::clone(&is_active);
        let toggle_tx_clone = toggle_tx.clone();

        // Tray and Hotkey event loop (blocking, should run in its own thread or main thread)
        std::thread::spawn(move || {
            let tray_channel = TrayIconEvent::receiver();
            let menu_channel = MenuEvent::receiver();
            let hotkey_channel = GlobalHotKeyEvent::receiver();

            loop {
                if let Ok(_event) = tray_channel.try_recv() {
                    // Handle tray click if needed
                }
                if let Ok(event) = menu_channel.try_recv() {
                    if event.id == quit_id {
                        std::process::exit(0);
                    }
                }
                if let Ok(event) = hotkey_channel.try_recv() {
                    if event.id == hotkey_id && event.state == global_hotkey::HotKeyState::Pressed {
                        let _ = toggle_tx_clone.blocking_send(());
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        });

        Ok(Self {
            _tray_icon: tray_icon,
            _manager: manager,
            _hotkey: hotkey,
        })
    }

    pub fn update_state(&mut self, active: bool) -> Result<()> {
        let (r, g, b) = if active { (0, 255, 0) } else { (255, 0, 0) };
        let icon = create_icon(r, g, b);
        self._tray_icon.set_icon(Some(icon))?;
        Ok(())
    }
}

fn create_icon(r: u8, g: u8, b: u8) -> tray_icon::Icon {
    let mut img = RgbaImage::new(64, 64);
    for x in 0..64 {
        for y in 0..64 {
            let dist = ((x as f32 - 32.0).powi(2) + (y as f32 - 32.0).powi(2)).sqrt();
            if dist < 30.0 {
                img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
            } else {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
            }
        }
    }
    let (width, height) = img.dimensions();
    tray_icon::Icon::from_rgba(img.into_raw(), width, height).unwrap()
}
