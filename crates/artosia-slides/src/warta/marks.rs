//! The season marks: sixteen one-colour icons on a 24 unit grid, drawn by Rune's icon painter in a
//! palette role (`docs/plans/artosia/seasons-design.md` section 3; geometry as designed in `seasons/marks/*.svg`).

use rune::Icon;

static SEASON_ADVENT: Icon = Icon {
    name: "season-advent",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="8.7" y="10.5" width="6.6" height="10.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M12 2.5C12.44 4.16 14.2 5.44 14.2 6.7A2.2 2.2 0 0 1 9.8 6.7C9.8 5.44 11.56 4.16 12 2.5Z" fill="currentColor" stroke="none"/></g>"#,
};
static SEASON_ADVENT_1: Icon = Icon {
    name: "season-advent-1",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M3.9 2.5C4.24 3.85 5.6 4.89 5.6 6A1.7 1.7 0 0 1 2.2 6C2.2 4.89 3.56 3.85 3.9 2.5Z" fill="currentColor" stroke="none"/><rect x="7.6" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><rect x="13" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><rect x="18.4" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M3 19.5Q12 22.1 21 19.5"/></g>"#,
};
static SEASON_ADVENT_2: Icon = Icon {
    name: "season-advent-2",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M3.9 2.5C4.24 3.85 5.6 4.89 5.6 6A1.7 1.7 0 0 1 2.2 6C2.2 4.89 3.56 3.85 3.9 2.5Z" fill="currentColor" stroke="none"/><rect x="7.6" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M9.3 2.5C9.64 3.85 11 4.89 11 6A1.7 1.7 0 0 1 7.6 6C7.6 4.89 8.96 3.85 9.3 2.5Z" fill="currentColor" stroke="none"/><rect x="13" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><rect x="18.4" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M3 19.5Q12 22.1 21 19.5"/></g>"#,
};
static SEASON_ADVENT_3: Icon = Icon {
    name: "season-advent-3",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M3.9 2.5C4.24 3.85 5.6 4.89 5.6 6A1.7 1.7 0 0 1 2.2 6C2.2 4.89 3.56 3.85 3.9 2.5Z" fill="currentColor" stroke="none"/><rect x="7.6" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M9.3 2.5C9.64 3.85 11 4.89 11 6A1.7 1.7 0 0 1 7.6 6C7.6 4.89 8.96 3.85 9.3 2.5Z" fill="currentColor" stroke="none"/><rect x="13" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M14.7 2.5C15.04 3.85 16.4 4.89 16.4 6A1.7 1.7 0 0 1 13 6C13 4.89 14.36 3.85 14.7 2.5Z" fill="currentColor" stroke="none"/><rect x="18.4" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M3 19.5Q12 22.1 21 19.5"/></g>"#,
};
static SEASON_ADVENT_4: Icon = Icon {
    name: "season-advent-4",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M3.9 2.5C4.24 3.85 5.6 4.89 5.6 6A1.7 1.7 0 0 1 2.2 6C2.2 4.89 3.56 3.85 3.9 2.5Z" fill="currentColor" stroke="none"/><rect x="7.6" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M9.3 2.5C9.64 3.85 11 4.89 11 6A1.7 1.7 0 0 1 7.6 6C7.6 4.89 8.96 3.85 9.3 2.5Z" fill="currentColor" stroke="none"/><rect x="13" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M14.7 2.5C15.04 3.85 16.4 4.89 16.4 6A1.7 1.7 0 0 1 13 6C13 4.89 14.36 3.85 14.7 2.5Z" fill="currentColor" stroke="none"/><rect x="18.4" y="9" width="3.4" height="8.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M20.1 2.5C20.44 3.85 21.8 4.89 21.8 6A1.7 1.7 0 0 1 18.4 6C18.4 4.89 19.76 3.85 20.1 2.5Z" fill="currentColor" stroke="none"/><path d="M3 19.5Q12 22.1 21 19.5"/></g>"#,
};
static SEASON_CHRISTMAS: Icon = Icon {
    name: "season-christmas",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 1.8L13.3 8.86L16.67 7.33L15.14 10.7L20.8 12L15.14 13.3L16.67 16.67L13.3 15.14L12 20.8L10.7 15.14L7.33 16.67L8.86 13.3L3.2 12L8.86 10.7L7.33 7.33L10.7 8.86Z" fill="currentColor" stroke="currentColor" stroke-width="1"/></g>"#,
};
static SEASON_EPIPHANY: Icon = Icon {
    name: "season-epiphany",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 1.5Q12.9 4.5 15.9 5.4Q12.9 6.3 12 9.3Q11.1 6.3 8.1 5.4Q11.1 4.5 12 1.5 Z" fill="currentColor" stroke="currentColor" stroke-width="1"/><path d="M12 14.2C9.9 12.7 6.5 12.4 3.2 13.4V20.4C6.5 19.4 9.9 19.7 12 21.2C14.1 19.7 17.5 19.4 20.8 20.4V13.4C17.5 12.4 14.1 12.7 12 14.2ZM12 14.2V21.2"/></g>"#,
};
static SEASON_LENT: Icon = Icon { name: "season-lent", view: 24.0, body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 3.5H14V8H19V12H14V20.5H10V12H5V8H10Z"/></g>"# };
static SEASON_PALM: Icon = Icon {
    name: "season-palm",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 20.5C8 15 11.5 9 19.5 4.5"/><path d="M7.62 16.31Q11.77 15.31 13.54 17.34"/><path d="M7.62 16.31Q6.38 12.22 3.73 11.73"/><path d="M9.44 13.45Q13.41 12.9 14.87 14.96"/><path d="M9.44 13.45Q8.66 9.52 6.23 8.82"/><path d="M11.54 10.82Q15.01 10.72 16.07 12.64"/><path d="M11.54 10.82Q11.25 7.36 9.23 6.52"/><path d="M13.94 8.43Q16.6 8.67 17.23 10.23"/><path d="M13.94 8.43Q14.02 5.76 12.55 4.94"/></g>"#,
};
static SEASON_GOOD_FRIDAY: Icon = Icon {
    name: "season-good-friday",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2.5V14M7.5 6.8H16.5"/><ellipse cx="12" cy="18.4" rx="8.2" ry="2.4"/><path d="M5.6 16.9L4.51 13.7"/><path d="M8.8 16.19L8.26 12.99"/><path d="M12 16L12 12.8"/><path d="M15.2 16.19L15.74 12.99"/><path d="M18.4 16.9L19.49 13.7"/></g>"#,
};
static SEASON_EASTER: Icon = Icon {
    name: "season-easter",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 20.5H21.5"/><path d="M8.5 20.5V16C8.5 12.6 11 10.8 14 10.8C17 10.8 19.5 12.6 19.5 16V20.5"/><path d="M12 20.5V17.6A2 2 0 0 1 16 17.6V20.5"/><circle cx="5.1" cy="16.9" r="3"/><path d="M11.4 10.8A2.6 2.6 0 0 1 16.6 10.8Z" fill="currentColor" stroke="none"/><path d="M10.03 8.69L8.17 7.7"/><path d="M11.68 6.94L10.6 5.14"/><path d="M14 6.3L14 4.2"/><path d="M16.32 6.94L17.4 5.14"/><path d="M17.97 8.69L19.83 7.7"/></g>"#,
};
static SEASON_ASCENSION: Icon = Icon {
    name: "season-ascension",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 1.6Q12.8 6.2 15.1 7Q12.8 7.8 12 12.4Q11.2 7.8 8.9 7Q11.2 6.2 12 1.6 Z" fill="currentColor" stroke="none"/><path d="M5.28 21H18.06A3.41 3.41 0 0 0 18.25 13.9A5.11 5.11 0 0 0 8.58 13.5A3.6 3.6 0 0 0 5.28 21Z"/></g>"#,
};
static SEASON_PENTECOST: Icon = Icon {
    name: "season-pentecost",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21.2 13L18.9 13.5C18.9 11.2 17.4 10.2 15.8 11C14.4 11.7 14.3 13.4 12.8 14.6C11 16 7.8 16.6 2.8 18.4C6 18.8 9 19.8 11.4 20C14.8 20.2 18 18.6 19.2 16C19.8 14.8 20.3 13.8 21.2 13Z"/><path d="M13 14C12.2 10.2 9.4 7.2 4.6 6C5 10.2 7.4 13.8 12 15.8"/><path d="M18.75 2C18.94 3.32 20.5 4.14 20.5 6.12C20.5 7.61 19.49 8.6 18.2 8.6C16.91 8.6 15.9 7.61 15.9 6.29C15.9 5.3 16.54 4.72 16.91 4.23C17 4.89 17.37 5.22 17.74 5.3C17.65 4.06 17.92 2.83 18.75 2Z" fill="currentColor" stroke="none"/></g>"#,
};
static SEASON_REFORMATION: Icon = Icon {
    name: "season-reformation",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 7.5C9.5 5.6 5.5 5.2 2.6 6.2V17.6C5.5 16.6 9.5 17 12 19C14.5 17 18.5 16.6 21.4 17.6V6.2C18.5 5.2 14.5 5.6 12 7.5ZM12 7.5V19"/><path d="M5.6 10.2C6.8 10 8.2 10.2 9.2 10.7M5.6 13.4C6.8 13.2 8.2 13.4 9.2 13.9M14.8 10.7C15.8 10.2 17.2 10 18.4 10.2M14.8 13.9C15.8 13.4 17.2 13.2 18.4 13.4"/></g>"#,
};
static SEASON_HARVEST: Icon = Icon {
    name: "season-harvest",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 21.5V13.5"/><path d="M10.2 16.82Q10.66 12.68 7.4 11.98Q6.38 15.15 10.2 16.82Z" fill="currentColor" stroke="none"/><path d="M13.8 16.82Q17.62 15.15 16.6 11.98Q13.34 12.68 13.8 16.82Z" fill="currentColor" stroke="none"/><path d="M10.2 13.62Q10.66 9.48 7.4 8.78Q6.38 11.95 10.2 13.62Z" fill="currentColor" stroke="none"/><path d="M13.8 13.62Q17.62 11.95 16.6 8.78Q13.34 9.48 13.8 13.62Z" fill="currentColor" stroke="none"/><path d="M10.2 10.42Q10.66 6.28 7.4 5.58Q6.38 8.75 10.2 10.42Z" fill="currentColor" stroke="none"/><path d="M13.8 10.42Q17.62 8.75 16.6 5.58Q13.34 6.28 13.8 10.42Z" fill="currentColor" stroke="none"/><path d="M12 8.2Q14.55 4.24 12 1.6Q9.45 4.24 12 8.2Z" fill="currentColor" stroke="none"/></g>"#,
};
static SEASON_NEW_YEAR: Icon = Icon {
    name: "season-new-year",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2.8Q13.5 10.5 21.2 12Q13.5 13.5 12 21.2Q10.5 13.5 2.8 12Q10.5 10.5 12 2.8 Z" fill="currentColor" stroke="none"/></g>"#,
};

/// The mark called `name` (`advent`, `advent-1` to `advent-4`, `christmas`, `palm`, ...).
pub fn mark(name: &str) -> Option<&'static Icon> {
    Some(match name {
        "advent" => &SEASON_ADVENT,
        "advent-1" => &SEASON_ADVENT_1,
        "advent-2" => &SEASON_ADVENT_2,
        "advent-3" => &SEASON_ADVENT_3,
        "advent-4" => &SEASON_ADVENT_4,
        "christmas" => &SEASON_CHRISTMAS,
        "epiphany" => &SEASON_EPIPHANY,
        "lent" => &SEASON_LENT,
        "palm" => &SEASON_PALM,
        "good-friday" => &SEASON_GOOD_FRIDAY,
        "easter" => &SEASON_EASTER,
        "ascension" => &SEASON_ASCENSION,
        "pentecost" => &SEASON_PENTECOST,
        "reformation" => &SEASON_REFORMATION,
        "harvest" => &SEASON_HARVEST,
        "new-year" => &SEASON_NEW_YEAR,
        _ => return None,
    })
}

/// Every mark with its name, for tests.
#[cfg(test)]
pub const ALL: [&str; 16] = ["advent", "advent-1", "advent-2", "advent-3", "advent-4", "christmas", "epiphany", "lent", "palm", "good-friday", "easter", "ascension", "pentecost", "reformation", "harvest", "new-year"];
