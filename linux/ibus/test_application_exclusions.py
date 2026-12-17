"""Run with dbus-run-session -- /usr/bin/python3 linux/ibus/test_application_exclusions.py."""

import json
import os
from pathlib import Path
import runpy
import tempfile
import time
import unittest
from unittest.mock import patch

from gi.repository import Gio, GLib

ENGINE = runpy.run_path(str(Path(__file__).with_name("entropy-ibus-engine")), run_name="entropy_engine_test")
IBus = ENGINE["IBus"]
NAME = "org.ergohaven.Entropy.Foreground1"
PATH = "/org/ergohaven/Entropy/Foreground1"
XML = f'''<node><interface name="{NAME}">
  <method name="GetActiveWindow">
    <arg type="b" direction="out"/><arg type="s" direction="out"/>
    <arg type="s" direction="out"/><arg type="s" direction="out"/>
    <arg type="u" direction="out"/>
  </method>
  <signal name="ActiveWindowChanged">
    <arg type="b"/><arg type="s"/><arg type="s"/><arg type="s"/><arg type="u"/>
  </signal>
  <method name="GetActiveApplicationKey"><arg type="s" direction="out"/></method>
  <signal name="ActiveApplicationKeyChanged"><arg type="s"/></signal>
</interface></node>'''


def settle():
    context = GLib.MainContext.default()
    deadline = time.monotonic() + 0.1
    while time.monotonic() < deadline:
        while context.pending():
            context.iteration(False)
        time.sleep(0.001)


class CaptureEngine(ENGINE["EntropyEngine"]):
    def __init__(self, connection, path):
        super().__init__(connection=connection, object_path=path)
        self._text_expander = ENGINE["TextExpanderRuntime"]()
        self.commits = []

    def get_surrounding_text(self):
        return None, None, None

    def delete_surrounding_text(self, *_):
        return True

    def commit_text(self, value):
        self.commits.append(value.get_text())


class ApplicationExclusions(unittest.TestCase):
    def setUp(self):
        self.assertIn("DBUS_SESSION_BUS_ADDRESS", os.environ, "Use an isolated dbus-run-session")
        self.settings_dir = self.enterContext(tempfile.TemporaryDirectory())
        self.enterContext(patch.dict(os.environ, XDG_CONFIG_HOME=self.settings_dir,
                                     XDG_CURRENT_DESKTOP="ubuntu:GNOME", XDG_SESSION_TYPE="wayland"))
        config = Path(self.settings_dir, "entropy")
        config.mkdir()
        self.settings_path = config / "app_settings.json"
        self.write_blacklist("gnome:org.example.private.desktop, gnome:fallback-editor")
        IBus.init()
        connection = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.engine = CaptureEngine(connection, "/test/" + self._testMethodName)
        self.shell = Gio.DBusConnection.new_for_address_sync(
            os.environ["DBUS_SESSION_BUS_ADDRESS"],
            Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,
            None, None)
        self.addCleanup(self.shell.close_sync, None)
        self.focus = (True, "org.example.Normal.desktop", "Normal", "", 42)
        self.focus_key = "gnome:org.example.normal.desktop"
        self.register_shell(XML)
        self.own_name("RequestName", "(su)", (NAME, 0))

    def register_shell(self, xml):
        self.registration = self.shell.register_object(
            PATH, Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0],
            self.get_active_window, None, None,
        )

    def own_name(self, method, signature, args):
        return self.shell.call_sync(
            "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
            method, GLib.Variant(signature, args), None, Gio.DBusCallFlags.NONE, 500, None,
        ).unpack()[0]

    def write_blacklist(self, blacklist):
        self.settings_path.write_text(json.dumps({
            "text_expander_enabled": True,
            "text_expander_app_blacklist": blacklist,
            "text_expansion_rules": [{"trigger": ":z", "replacement": "expanded", "enabled": True}],
        }))

    def get_active_window(self, _conn, _sender, _path, _interface, method, _args, invocation):
        if method == "GetActiveApplicationKey":
            invocation.return_value(GLib.Variant("(s)", (self.focus_key,)))
        else:
            invocation.return_value(GLib.Variant("(bsssu)", self.focus))

    def change_focus(self, key):
        self.focus_key = key
        self.shell.emit_signal(None, PATH, NAME, "ActiveApplicationKeyChanged", GLib.Variant("(s)", (key,)))
        self.shell.flush_sync(None)
        settle()

    def type_trigger(self, expect_expanded):
        self.engine.commits.clear()
        results = [self.engine.do_process_key_event(ord(ch), 0, 0) for ch in ":z"]
        self.assertEqual(results, [False, expect_expanded])
        self.assertEqual(self.engine.commits, ["expanded"] if expect_expanded else [])

    def test_existing_rule_expands_in_allowed_app_but_not_in_excluded_app(self):
        self.engine.do_focus_in_id("/test/context", "gnome-shell")
        settle()
        self.type_trigger(True)
        # The raw v4 reply still identifies Normal. The provided key, not a
        # client re-derivation from the old API, must drive suppression.
        self.change_focus("gnome:org.example.private.desktop")
        self.type_trigger(False)
        self.change_focus("gnome:fallback-editor")
        self.type_trigger(False)
        self.engine.commits.clear()
        self.engine._commit_text_expander_aware_text(":z")
        self.assertEqual("".join(self.engine.commits), ":z")
        self.change_focus("gnome:org.example.normal.desktop")
        self.type_trigger(True)

    def test_unavailable_focus_passes_typing_and_never_uses_stale_allowed_window(self):
        self.engine.emit("focus-in")
        settle()
        self.type_trigger(True)
        self.engine.emit("focus-out")
        self.type_trigger(False)
        self.engine.emit("focus-in")
        settle()
        self.type_trigger(True)
        self.change_focus("")
        self.type_trigger(False)
        self.change_focus("gnome:org.example.normal.desktop")
        self.type_trigger(True)
        self.own_name("ReleaseName", "(s)", (NAME,))
        settle()
        self.type_trigger(False)
        self.own_name("RequestName", "(su)", (NAME, 0))
        settle()
        self.type_trigger(True)

    def test_no_exclusion_preserves_expansion_without_shell(self):
        self.write_blacklist("")
        self.own_name("ReleaseName", "(s)", (NAME,))
        self.type_trigger(True)

    def test_v4_service_does_not_infer_a_key_from_raw_window_metadata(self):
        self.shell.unregister_object(self.registration)
        self.register_shell("\n".join(line for line in XML.splitlines() if "ApplicationKey" not in line))
        self.engine.do_focus_in_id("/test/context", "gnome-shell")
        settle()
        self.type_trigger(False)


if __name__ == "__main__":
    unittest.main()
