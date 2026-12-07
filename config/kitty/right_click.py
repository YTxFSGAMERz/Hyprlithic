from kitty.clipboard import get_clipboard_string
from kittens.tui.handler import result_handler


def main(args):
    pass


@result_handler(no_ui=True)
def handle_result(args, answer, target_window_id, boss):
    w = boss.window_id_map.get(target_window_id)
    if w is None:
        return
    if w.has_selection():
        w.copy_or_noop()
        w.clear_selection()
    else:
        text = get_clipboard_string()
        if text:
            w.paste_with_actions(text.rstrip('\r\n'))
            w.send_text('all', '\r')
