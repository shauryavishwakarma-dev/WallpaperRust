import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import { Workspace } from 'resource:///org/gnome/shell/ui/workspace.js';
import { WorkspaceThumbnail } from 'resource:///org/gnome/shell/ui/workspaceThumbnail.js';
import * as AltTab from 'resource:///org/gnome/shell/ui/altTab.js';
import { Extension, InjectionManager } from 'resource:///org/gnome/shell/extensions/extension.js';

const DBUS_IFACE = `
<node>
  <interface name="io.github.frame_rust.GnomeBridge">
    <method name="GetMonitors">
      <arg type="s" direction="out" name="json"/>
    </method>
    <method name="GetFullscreenMonitors">
      <arg type="s" direction="out" name="json"/>
    </method>
    <method name="GetFocusedAppId">
      <arg type="s" direction="out" name="appId"/>
    </method>
    <method name="SetWallpaperWindow">
      <arg type="s" direction="in" name="title"/>
      <arg type="b" direction="out" name="ok"/>
    </method>
  </interface>
</node>`;

export default class FrameRustBridgeExtension extends Extension {
    enable() {
        this._trackedActors = [];
        this._injectionManager = new InjectionManager();
        this._injectionManager.overrideMethod(Workspace.prototype, '_isOverviewWindow', (original) => {
            return function (win) {
                const metaWin = win?.get_meta_window ? win.get_meta_window() : win;
                if (metaWin && (metaWin.get_title() || '').includes('frame-rust-wallpaper')) {
                    return false;
                }
                return original.call(this, win);
            };
        });
        try {
            if (WorkspaceThumbnail?.prototype?._isOverviewWindow) {
                this._injectionManager.overrideMethod(
                    WorkspaceThumbnail.prototype,
                    '_isOverviewWindow',
                    (original) => {
                        return function (win) {
                            const metaWin = win?.get_meta_window ? win.get_meta_window() : win;
                            if (metaWin && (metaWin.get_title() || '').includes('frame-rust-wallpaper')) {
                                return false;
                            }
                            return original.call(this, win);
                        };
                    }
                );
            }
        } catch (_err) {
            // Optional workspace thumbnail filter.
        }
        try {
            if (AltTab.WindowSwitcherPopup?.prototype?._getWindowList) {
                this._injectionManager.overrideMethod(
                    AltTab.WindowSwitcherPopup.prototype,
                    '_getWindowList',
                    (original) => {
                        return function (...args) {
                            return original.apply(this, args).filter(
                                (w) => !(w?.get_title?.() || '').includes('frame-rust-wallpaper')
                            );
                        };
                    }
                );
            }
        } catch (_err) {
            // Optional Alt+Tab filter; ignore if GNOME Shell internals differ.
        }
        this._dbus = Gio.DBusExportedObject.wrapJSObject(DBUS_IFACE, this);
        this._dbus.export(Gio.DBus.session, '/io/github/frame_rust/GnomeBridge');
        this._ownerId = Gio.bus_own_name(
            Gio.BusType.SESSION,
            'io.github.frame_rust.GnomeBridge',
            Gio.BusNameOwnerFlags.REPLACE,
            null,
            null,
            null
        );
        this._restackId = global.display.connect('restacked', () => {
            this._scheduleLower();
        });
        this._switchWsId = global.window_manager.connect('switch-workspace', () => {
            this._scheduleLower();
        });
        this._overviewHiddenId = Main.overview.connect('hidden', () => {
            this._scheduleLower();
        });
    }

    disable() {
        if (this._lowerIdleId) {
            GLib.source_remove(this._lowerIdleId);
            this._lowerIdleId = 0;
        }
        if (this._overviewHiddenId) {
            Main.overview.disconnect(this._overviewHiddenId);
            this._overviewHiddenId = 0;
        }
        if (this._injectionManager) {
            this._injectionManager.clear();
            this._injectionManager = null;
        }
        if (this._restackId) {
            global.display.disconnect(this._restackId);
            this._restackId = 0;
        }
        if (this._switchWsId) {
            global.window_manager.disconnect(this._switchWsId);
            this._switchWsId = 0;
        }
        if (this._trackedActors) {
            for (const entry of this._trackedActors) {
                try {
                    if (entry.actor) {
                        entry.actor.reactive = true;
                    }
                } catch (_err) {
                    // Window may already be destroyed.
                }
            }
            this._trackedActors = [];
        }
        if (this._dbus) {
            this._dbus.unexport();
            this._dbus = null;
        }
        if (this._ownerId) {
            Gio.bus_unown_name(this._ownerId);
            this._ownerId = 0;
        }
    }

    _scheduleLower() {
        if (this._lowerIdleId) {
            return;
        }
        this._lowerIdleId = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._lowerIdleId = 0;
            this._lowerTracked();
            return GLib.SOURCE_REMOVE;
        });
    }

    _placeAboveBackground(actor, metaWin) {
        const winGroup = global.window_group;
        const bgGroup = Main.layoutManager._backgroundGroup;
        if (winGroup && bgGroup && actor.get_parent() === winGroup && bgGroup.get_parent() === winGroup) {
            winGroup.set_child_above_sibling(actor, bgGroup);
        } else {
            metaWin.lower();
        }
    }

    _lowerTracked() {
        if (!this._trackedActors) return;
        this._trackedActors = this._trackedActors.filter((entry) => {
            try {
                if (!entry.metaWin || !entry.metaWin.get_compositor_private()) {
                    return false;
                }
                this._placeAboveBackground(entry.actor, entry.metaWin);
                return true;
            } catch (_err) {
                return false;
            }
        });
    }

    GetMonitors() {
        const display = global.display;
        const count = display.get_n_monitors();
        const primary = display.get_primary_monitor();
        const out = [];
        for (let i = 0; i < count; i++) {
            const rect = display.get_monitor_geometry(i);
            const scale = display.get_monitor_scale(i) || 1.0;
            out.push({
                index: i,
                name: `GNOME-${i}`,
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
                scale,
                isPrimary: i === primary,
            });
        }
        return JSON.stringify(out);
    }

    GetFullscreenMonitors() {
        const display = global.display;
        const count = display.get_n_monitors();
        const fs = [];
        for (let i = 0; i < count; i++) {
            if (display.get_monitor_in_fullscreen(i)) {
                fs.push(`GNOME-${i}`);
            }
        }
        return JSON.stringify(fs);
    }

    GetFocusedAppId() {
        const win = global.display.focus_window;
        if (!win) {
            return '';
        }
        return (win.get_wm_class() || '').toLowerCase();
    }

    SetWallpaperWindow(title) {
        const actors = global.get_window_actors();
        for (const actor of actors) {
            const metaWin = actor.get_meta_window();
            if (!metaWin) {
                continue;
            }
            if ((metaWin.get_title() || '').includes(title)) {
                try {
                    const monIdx = global.display.get_primary_monitor();
                    const rect = global.display.get_monitor_geometry(monIdx);
                    if (metaWin.is_fullscreen?.()) {
                        metaWin.unmake_fullscreen();
                    }
                    metaWin.unmaximize?.();
                    metaWin.set_type?.(Meta.WindowType.DESKTOP);
                    metaWin.stick();
                    metaWin.make_below?.();
                    metaWin.move_resize_frame(false, rect.x, rect.y, rect.width, rect.height);
                    actor.reactive = false;
                    // Place strictly above `_backgroundGroup` (covering the static wallpaper)
                    // while remaining below `ding` desktop icons, normal windows, dock, and top bar.
                    this._placeAboveBackground(actor, metaWin);
                    if (!this._trackedActors.some((e) => e.actor === actor)) {
                        this._trackedActors.push({ actor, metaWin });
                    }
                    return true;
                } catch (_err) {
                    return false;
                }
            }
        }
        return false;
    }
}
