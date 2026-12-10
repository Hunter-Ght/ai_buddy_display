# dmgbuild settings for the LX04 companion DMG: a small window with the app on the left, the
# Applications folder on the right and the background from scripts/dmg_background.py between
# them (keep the sizes and positions in step with that script).
#
#   dmgbuild -s scripts/dmg_settings.py -D app=<path.app> -D background=<tiff> "<volume name>" <out.dmg>
import os.path

application = defines["app"]  # noqa: F821 (provided by dmgbuild)
appname = os.path.basename(application)

format = "UDZO"
compression_level = 9
filesystem = "HFS+"
files = [application]
symlinks = {"Applications": "/Applications"}
hide_extensions = [appname]

background = defines["background"]  # noqa: F821
window_rect = ((200, 160), (560, 360))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
icon_size = 96
text_size = 12
arrange_by = None
icon_locations = {
    appname: (150, 150),
    "Applications": (410, 150),
}
