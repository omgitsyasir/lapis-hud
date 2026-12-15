//! Connecting, and making the window so that it takes no input until the quick menu asks.

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    AtomEnum, ClipOrdering, ColormapAlloc, ConnectionExt as _, CreateGCAux, CreateWindowAux,
    EventMask, PropMode, VisualClass, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::said;

/// A connection with the window ready, not yet mapped.
pub(super) struct Opened {
    pub(super) connection: RustConnection,
    pub(super) root: Window,
    pub(super) window: Window,
    pub(super) context: u32,
    /// The atom whose selection a compositing manager owns.
    pub(super) compositor: u32,
}

pub(super) fn open() -> Result<Opened, String> {
    let (connection, screen_number) = x11rb::connect(None).map_err(said)?;
    let screen = &connection.setup().roots[screen_number];
    let root = screen.root;
    let visual = screen
        .allowed_depths
        .iter()
        .filter(|depth| depth.depth == 32)
        .flat_map(|depth| &depth.visuals)
        .find(|visual| {
            visual.class == VisualClass::TRUE_COLOR
                && visual.red_mask == 0x00ff_0000
                && visual.green_mask == 0x0000_ff00
                && visual.blue_mask == 0x0000_00ff
        })
        .ok_or("X11: the screen has no 32-bit visual")?
        .visual_id;

    // Without input shapes the window would take the clicks meant for the game.
    let found = connection.extension_information(shape::X11_EXTENSION_NAME);
    found
        .map_err(said)?
        .ok_or("X11: no shape extension, so clicks could not pass through")?;
    let version = connection.shape_query_version().map_err(said)?;
    let version = version.reply().map_err(said)?;
    if (version.major_version, version.minor_version) < (1, 1) {
        return Err("X11: the shape extension is too old for input shapes".into());
    }

    let name = format!("_NET_WM_CM_S{screen_number}");
    let compositor = atom(&connection, &name)?;
    let window = create_window(&connection, root, visual)?;
    let context = connection.generate_id().map_err(said)?;
    connection
        .create_gc(context, window, &CreateGCAux::new())
        .map_err(said)?;
    connection.flush().map_err(said)?;

    Ok(Opened {
        connection,
        root,
        window,
        context,
        compositor,
    })
}

fn atom(connection: &RustConnection, name: &str) -> Result<u32, String> {
    let request = connection.intern_atom(false, name.as_bytes());
    Ok(request.map_err(said)?.reply().map_err(said)?.atom)
}

/// The window, not yet mapped, with its input region already empty.
fn create_window(connection: &RustConnection, root: Window, visual: u32) -> Result<Window, String> {
    let colormap = connection.generate_id().map_err(said)?;
    connection
        .create_colormap(ColormapAlloc::NONE, colormap, root, visual)
        .map_err(said)?;
    let window = connection.generate_id().map_err(said)?;
    let attributes = CreateWindowAux::new()
        .background_pixel(0)
        .border_pixel(0)
        .colormap(colormap)
        // The window manager leaves it alone, and so never gives it focus.
        .override_redirect(1)
        .event_mask(EventMask::EXPOSURE | EventMask::KEY_PRESS);
    connection
        .create_window(
            32,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &attributes,
        )
        .map_err(said)?
        .check()
        .map_err(said)?;
    // Before it is ever mapped, and checked: a window that takes clicks must not show.
    connection
        .shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[],
        )
        .map_err(said)?
        .check()
        .map_err(said)?;

    let class = b"lapis-hud\0LapisHud\0";
    connection
        .change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            class,
        )
        .map_err(said)?;
    // The first flag says the second word, "takes input", is meant; it is no.
    let hints = [1, 0, 0, 0, 0, 0, 0, 0, 0];
    connection
        .change_property32(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_HINTS,
            AtomEnum::WM_HINTS,
            &hints,
        )
        .map_err(said)?;
    let kind = atom(connection, "_NET_WM_WINDOW_TYPE")?;
    let notification = atom(connection, "_NET_WM_WINDOW_TYPE_NOTIFICATION")?;
    connection
        .change_property32(
            PropMode::REPLACE,
            window,
            kind,
            AtomEnum::ATOM,
            &[notification],
        )
        .map_err(said)?;
    Ok(window)
}
