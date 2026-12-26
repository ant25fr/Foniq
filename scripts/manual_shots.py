#!/usr/bin/env python3
"""Photographs every instrument and effect card for the manual (Linux, X11).

The application runs in a nested X server (Xephyr) with settings of its own,
so the user's desktop and preferences are left alone.

    cargo build --bin foniq
    cargo run -p foniq-ui --example make_manual_shots -- <work>/proj
    python3 scripts/manual_shots.py <work> [name ...]
"""
import ctypes, ctypes.util, glob, os, subprocess, sys, time

from PIL import Image

DISPLAY = ":9"
work = os.path.abspath(sys.argv[1])
only = set(sys.argv[2:])
os.makedirs(f"{work}/shots", exist_ok=True)
os.makedirs(f"{work}/cfg/foniq", exist_ok=True)
with open(f"{work}/cfg/foniq/ui.json", "w") as f:
    f.write('{"show_welcome_screen":false,"language":"french","check_for_updates":false}')

x11 = ctypes.CDLL(ctypes.util.find_library("X11"))
xtst = ctypes.CDLL(ctypes.util.find_library("Xtst"))
x11.XOpenDisplay.restype = ctypes.c_void_p


def click(display, x, y):
    xtst.XTestFakeMotionEvent(ctypes.c_void_p(display), 0, x, y, 0)
    x11.XFlush(ctypes.c_void_p(display))
    time.sleep(0.3)
    for down in (1, 0):
        xtst.XTestFakeButtonEvent(ctypes.c_void_p(display), 1, down, 0)
        x11.XFlush(ctypes.c_void_p(display))
        time.sleep(0.15)


def widen(display):
    """Gives the application's window the whole width: no window manager here."""
    x = ctypes.c_void_p(display)
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    root = x11.XDefaultRootWindow(x)
    parent, top = ctypes.c_ulong(), ctypes.c_ulong()
    children = ctypes.POINTER(ctypes.c_ulong)()
    count = ctypes.c_uint()
    x11.XQueryTree(x, ctypes.c_ulong(root), ctypes.byref(parent), ctypes.byref(top),
                   ctypes.byref(children), ctypes.byref(count))
    for index in range(count.value):
        x11.XMoveResizeWindow(x, ctypes.c_ulong(children[index]), 0, 0, 1920, 900)
    x11.XFlush(x)


def card(shot, instrument):
    """The device's card: from its left edge to the gap after it."""
    image = Image.open(shot).convert("RGB")
    ground = image.getpixel((12, 650))

    def gap(x):
        return all(
            max(abs(a - b) for a, b in zip(image.getpixel((x, y)), ground)) <= 2
            for y in range(462, 840, 3))

    # An instrument stands after the MIDI Effects panel.
    left = 100 if instrument else 12
    while not gap(left):
        left += 1
    if instrument:
        while gap(left):
            left += 1
    else:
        left = 18
    right = left + 100
    while right < image.width - 1 and not gap(right):
        right += 1
    return image.crop((left, 455, right, 844))


server = subprocess.Popen(
    ["Xephyr", DISPLAY, "-screen", "1920x1000"],
    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    time.sleep(2)
    display = x11.XOpenDisplay(DISPLAY.encode())
    env = dict(os.environ, DISPLAY=DISPLAY,
               XDG_CONFIG_HOME=f"{work}/cfg", XDG_DATA_HOME=f"{work}/data")
    for path in sorted(glob.glob(f"{work}/proj/*.foniq")):
        name = os.path.splitext(os.path.basename(path))[0]
        if only and name not in only:
            continue
        app = subprocess.Popen(["target/debug/foniq", path], env=env,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            time.sleep(7)
            widen(display)
            time.sleep(1)
            click(display, 395, 73)  # close the Browser
            time.sleep(0.5)
            if name == "notes-piano":
                click(display, 262, 175)  # the note clip
                time.sleep(0.5)
                click(display, 36, 600)  # its Clip editor
            elif name == "notes-steps":
                click(display, 262, 175)  # the note clip
                time.sleep(0.5)
                click(display, 152, 565)  # the Step Sequencer tab
            else:
                click(display, 80, 600)  # the Devices tab
            # The pointer away, so that nothing is drawn hovered.
            xtst.XTestFakeMotionEvent(ctypes.c_void_p(display), 0, 1900, 960, 0)
            x11.XFlush(ctypes.c_void_p(display))
            time.sleep(1.5)
            shot = f"{work}/shots/{name}.png"
            subprocess.run(["import", "-window", "root", shot], env=env, check=True)
            if name.startswith("notes-"):
                piece = Image.open(shot).crop((8, 426, 1912, 866))
            else:
                piece = card(shot, name.startswith("inst-"))
            piece.save(f"{work}/shots/{name}-card.png")
            print(name, piece.size, flush=True)
        finally:
            app.terminate()
            app.wait(timeout=20)
finally:
    server.terminate()
