//! Line icons on a 24-pixel grid.

use leptos::prelude::*;

macro_rules! icons {
    ($($name:ident $class:literal => $($path:literal)+;)+) => {$(
        #[component]
        pub fn $name() -> impl IntoView {
            view! {
                <svg class=$class viewBox="0 0 24 24" aria-hidden="true">
                    $(<path d=$path />)+
                </svg>
            }
        }
    )+};
}

icons! {
    Play "icon icon-solid" => "M7 4.5v15l12-7.5z";
    Pause "icon icon-solid" => "M7 5h3v14H7z" "M14 5h3v14h-3z";
    Restart "icon" => "M4 5v5h5" "M4.6 10A8 8 0 1 1 4 14";
    Queue "icon" => "M4 7h16" "M4 12h16" "M4 17h10";
    Plus "icon" => "M12 5v14" "M5 12h14";
    Close "icon icon-small" => "M6 6l12 12" "M18 6L6 18";
    Back "icon" => "M14.5 5.5L8 12l6.5 6.5";
    Scissors "icon" => "M8.6 6.5a2.6 2.6 0 1 1-5.2 0 2.6 2.6 0 0 1 5.2 0z" "M8.6 17.5a2.6 2.6 0 1 1-5.2 0 2.6 2.6 0 0 1 5.2 0z" "M8.3 8L20 17" "M8.3 16L20 7";
    Sun "icon" => "M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0z" "M12 3v1M12 20v1M3 12h1M20 12h1M5.6 5.6l.7.7M17.7 17.7l.7.7M5.6 18.4l.7-.7M17.7 6.3l.7-.7";
    Moon "icon" => "M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5z";
}
