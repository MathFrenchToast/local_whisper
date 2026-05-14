import asyncio
import os
import platform
import signal
import subprocess
import sys
import threading
import time

import pyperclip
import pystray
import websockets
from PIL import Image, ImageDraw

# For native X11 hotkeys without freezing the UI
if platform.system() == "Linux":
    try:
        from Xlib import X, XK
        from Xlib.display import Display
        from Xlib.error import BadAccess
        HAS_XLIB = True
    except ImportError:
        HAS_XLIB = False
else:
    HAS_XLIB = False

# On Linux/Ubuntu, force appindicator for tray stability
if platform.system() == "Linux":
    os.environ['PYSTRAY_BACKEND'] = 'appindicator'

sys.path.append(os.getcwd())
from src.audio_recorder import AudioRecorder

# --- Configuration ---
ICON_SIZE = 64
COLOR_ACTIVE = (40, 167, 69, 255)  # Green
COLOR_INACTIVE = (220, 53, 69, 255)  # Red
COLOR_ERROR = (255, 193, 7, 255)  # Orange/Yellow for errors
AUTO_OFF_TIMEOUT = 60  # Seconds of silence before auto-disabling

class X11HotkeyListener(threading.Thread):
    """
    Native X11 listener using XGrabKey.
    Much more stable than pynput/XRecord and doesn't freeze the UI on sleep/lock.
    """
    def __init__(self, callback, key_name="F8"):
        super().__init__(daemon=True)
        self.callback = callback
        self.key_name = key_name
        self.stop_event = threading.Event()
        self.disp = None

    def run(self):
        try:
            self.disp = Display()
            root = self.disp.screen().root
            
            # Map F8 to keycode
            keysym = XK.string_to_keysym(self.key_name)
            keycode = self.disp.keysym_to_keycode(keysym)
            if not keycode:
                print(f"[X11] Could not find keycode for {self.key_name}")
                return

            # X11 is strict with Modifiers (NumLock, CapsLock). 
            # We must grab all combinations of these to be reliable.
            # 0: None, 2: CapsLock, 16: NumLock, 128: ScrollLock
            any_mod_masks = [0, X.LockMask, X.Mod2Mask, X.Mod5Mask, 
                            X.LockMask | X.Mod2Mask, X.LockMask | X.Mod5Mask, 
                            X.Mod2Mask | X.Mod5Mask, X.LockMask | X.Mod2Mask | X.Mod5Mask]

            for mask in any_mod_masks:
                try:
                    root.grab_key(keycode, mask, 1, X.GrabModeAsync, X.GrabModeAsync)
                except BadAccess:
                    print(f"[X11] Warning: F8 (mask {mask}) already grabbed by another app.")

            print(f"[X11] Native listener started for {self.key_name}")

            while not self.stop_event.is_set():
                if self.disp.pending_events() > 0:
                    event = self.disp.next_event()
                    if event.type == X.KeyPress:
                        self.callback()
                else:
                    time.sleep(0.1)
        except Exception as e:
            print(f"[X11] Listener Error: {e}")
        finally:
            if self.disp:
                self.disp.close()

    def stop(self):
        self.stop_event.set()

class TrayClient:
    def __init__(self, websocket_uri):
        self.websocket_uri = websocket_uri
        self.stop_event = threading.Event()
        self.is_typing_enabled = False
        self.paste_mode = False
        self.icon = None
        self.last_activity_time = time.time()
        self.hotkey_thread = None

        # Pre-generate icons
        self.icons = {
            "active": self.create_image(COLOR_ACTIVE),
            "inactive": self.create_image(COLOR_INACTIVE),
            "error": self.create_image(COLOR_ERROR),
        }

    def remote_toggle_handler(self, signum, frame):
        """Signal handler for SIGUSR1 (Remote Toggle)."""
        self.toggle_typing()

    def session_watchdog(self):
        """Detect system suspension by monitoring time jumps."""
        last_time = time.time()
        while not self.stop_event.is_set():
            time.sleep(2)
            current_time = time.time()
            if current_time - last_time > 10:
                print("\n[System] Sleep detected. Connection will reset.")
                if self.is_typing_enabled:
                    self.toggle_typing()
            if self.is_typing_enabled and (current_time - self.last_activity_time > AUTO_OFF_TIMEOUT):
                self.toggle_typing()
            last_time = current_time

    def create_image(self, color):
        image = Image.new("RGBA", (ICON_SIZE, ICON_SIZE), (0, 0, 0, 0))
        draw = ImageDraw.Draw(image)
        border_color = (0, 0, 0, 50)
        draw.ellipse((2, 2, ICON_SIZE - 2, ICON_SIZE - 2), fill=color, outline=border_color, width=2)
        mic_color = (255, 255, 255, 230)
        draw.rounded_rectangle((24, 14, 40, 38), radius=8, fill=mic_color)
        draw.arc((18, 26, 46, 44), start=0, end=180, fill=mic_color, width=3)
        draw.line((32, 44, 32, 52), fill=mic_color, width=3)
        draw.line((24, 52, 40, 52), fill=mic_color, width=3)
        return image

    def update_icon_state(self, state):
        if self.icon and state in self.icons:
            self.icon.icon = self.icons[state]

    def toggle_typing(self):
        self.is_typing_enabled = not self.is_typing_enabled
        if self.is_typing_enabled:
            self.last_activity_time = time.time()
        new_state = "active" if self.is_typing_enabled else "inactive"
        self.update_icon_state(new_state)
        print(f"State toggled: {new_state}")

    def on_exit_click(self, icon=None, item=None):
        print("Exiting...")
        self.stop_event.set()
        if self.hotkey_thread:
            self.hotkey_thread.stop()
        if self.icon:
            self.icon.stop()

    async def async_audio_loop(self):
        while not self.stop_event.is_set():
            try:
                async with websockets.connect(self.websocket_uri, open_timeout=5) as websocket:
                    print("Connected to server.")
                    self.update_icon_state("inactive" if not self.is_typing_enabled else "active")
                    recorder = AudioRecorder(rate=16000, chunk_size=1024, channels=1)

                    async def send_audio():
                        while not self.stop_event.is_set():
                            if self.is_typing_enabled:
                                if not recorder._running: recorder.start_recording()
                                try:
                                    for chunk in recorder.get_audio_chunk():
                                        if self.stop_event.is_set() or not self.is_typing_enabled: break
                                        await websocket.send(chunk.tobytes())
                                        await asyncio.sleep(0.001)
                                except Exception: break
                                finally:
                                    if recorder._running: recorder.stop_recording()
                            await asyncio.sleep(0.1)

                    async def receive_text():
                        while not self.stop_event.is_set():
                            try:
                                msg = await asyncio.wait_for(websocket.recv(), timeout=0.1)
                                text = msg.strip()
                                if text and self.is_typing_enabled:
                                    self.last_activity_time = time.time()
                                    self.inject_text(text + " ")
                            except asyncio.TimeoutError: continue
                            except Exception: break

                    await asyncio.gather(send_audio(), receive_text())
            except Exception as e:
                if not self.stop_event.is_set():
                    print(f"Connection lost ({e}). Retrying in 5s...")
                    await asyncio.sleep(5)

    def inject_text(self, text):
        if platform.system() == "Linux":
            subprocess.run(["xdotool", "type", "--clearmodifiers", "--delay", "50", text], check=False)
        else:
            # Basic Windows typing fallback
            pass

    def run(self):
        # Register Signal Handlers
        try:
            signal.signal(signal.SIGTERM, lambda s, f: self.on_exit_click())
            if platform.system() == "Linux":
                signal.signal(signal.SIGUSR1, self.remote_toggle_handler)
        except Exception: pass

        # Start native X11 listener if on Linux
        if HAS_XLIB:
            self.hotkey_thread = X11HotkeyListener(callback=self.toggle_typing)
            self.hotkey_thread.start()

        threading.Thread(target=self.session_watchdog, daemon=True).start()
        threading.Thread(target=lambda: asyncio.run(self.async_audio_loop()), daemon=True).start()

        self.icon = pystray.Icon(
            "Local Whisper",
            self.icons["inactive"],
            "Local Whisper",
            menu=pystray.Menu(
                pystray.MenuItem("Toggle (F8)", lambda i, item: self.toggle_typing()),
                pystray.MenuItem("Exit", self.on_exit_click),
            ),
        )
        self.icon.run()

if __name__ == "__main__":
    import argparse
    import psutil

    parser = argparse.ArgumentParser()
    parser.add_argument("--toggle", action="store_true")
    args = parser.parse_args()

    if args.toggle:
        # Remote control logic
        current_pid = os.getpid()
        for proc in psutil.process_iter(['pid', 'name', 'cmdline']):
            try:
                if proc.info['pid'] != current_pid:
                    cmd = " ".join(proc.info['cmdline'] or [])
                    if 'tray_client' in cmd or 'local_whisper' in cmd:
                        os.kill(proc.info['pid'], signal.SIGUSR1)
                        sys.exit(0)
            except Exception: continue
        print("Client not running.")
        sys.exit(1)

    uri = "ws://127.0.0.1:8000/ws/asr"
    TrayClient(uri).run()
