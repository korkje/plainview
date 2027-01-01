# How the disk image looks when it is opened. Finder keeps that in a file, which is made here
# and committed, so that the job with the signing keys runs no extra tools. To change it:
#   .github/image/make.sh
files = [(defines["app"], "Plainview.app")]
symlinks = {"Applications": "/Applications"}
background = defines["background"]
window_rect = ((200, 200), (640, 428))
default_view = "icon-view"
show_toolbar = show_sidebar = show_status_bar = show_pathbar = show_tab_view = False
icon_size = 128
text_size = 13
arrange_by = None
icon_locations = {"Plainview.app": (170, 180), "Applications": (470, 180)}
