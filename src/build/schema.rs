//! SQLite schema for data/market.sqlite.

pub const SCHEMA: &str = r#"
CREATE TABLE firm (
    frn                    TEXT PRIMARY KEY,
    name                   TEXT,
    status                 TEXT,
    type                   TEXT,
    network_name           TEXT,
    companies_house_number TEXT,
    -- "Status Effective Date" from the FCA Register (ISO), when loaded.
    authorised_since       TEXT,
    is_network             INTEGER NOT NULL DEFAULT 0,
    is_directly_authorised INTEGER,
    -- 1 for seed firms (closed, cancelling and status-less ones aren't
    -- loaded), NULL for network stubs (status unknown, not in the seed).
    is_active              INTEGER,
    -- Current client-facing people (person_role), set only for firms with
    -- role data ('counted_from_roles', or 'workplace_location (unconfirmed)'
    -- when read from the register's Workplace Location 1); never from the
    -- seed's headcount.
    client_facing_count    INTEGER,
    client_facing_source   TEXT NOT NULL DEFAULT 'none',
    postcode               TEXT,
    latitude               REAL,
    longitude              REAL,
    region                 TEXT,
    -- Local authority district from postcodes.io (admin_district) and its
    -- ONS code (e.g. E09000033); for a terminated postcode, the nearest
    -- live postcode's.
    district               TEXT,
    district_code          TEXT,
    has_location           INTEGER NOT NULL DEFAULT 0,
    -- 'pure' unless a seed firm's services include ACCOUNTANT, LEGAL or
    -- SOFTWARE, then 'mixed' (corporate advisory, insurance and mortgages
    -- don't count). advice_label says it in words: "Pure advice" or
    -- "Advice + accountancy and legal". NULL for network stubs (the seed
    -- lists no services for them).
    advice_focus           TEXT,
    advice_label           TEXT,
    location_source        TEXT,
    fca_url                TEXT,
    source                 TEXT NOT NULL,
    last_checked           TEXT
);

CREATE TABLE firm_contact (
    frn           TEXT NOT NULL REFERENCES firm(frn),
    address_type  TEXT NOT NULL,
    address_lines TEXT,
    town          TEXT,
    postcode      TEXT,
    phone         TEXT,
    email         TEXT,
    website       TEXT,
    contact_name  TEXT
);
CREATE INDEX firm_contact_frn ON firm_contact(frn);
-- Nearby firms: a latitude range first, then the exact distance.
CREATE INDEX firm_location ON firm(latitude, longitude) WHERE has_location = 1;

CREATE TABLE firm_service (
    frn     TEXT NOT NULL REFERENCES firm(frn),
    service TEXT NOT NULL,
    PRIMARY KEY (frn, service)
);

-- Network links. From the FCA's AR lists (link_source 'fca_ar') previous
-- ARs are kept too, with effective_to (their Termination Date), and a
-- member may not be a loaded firm (member_name keeps its name). Anything
-- counting members uses current_network_member.
CREATE TABLE network_member (
    network_frn    TEXT NOT NULL REFERENCES firm(frn),
    member_frn     TEXT NOT NULL,
    status         TEXT,
    effective_from TEXT,
    effective_to   TEXT,
    member_name    TEXT,
    link_source    TEXT NOT NULL,
    PRIMARY KEY (network_frn, member_frn)
);
CREATE INDEX network_member_member ON network_member(member_frn);
-- Current links to loaded firms: what the app shows and counts.
CREATE VIEW current_network_member AS
    SELECT m.* FROM network_member m
    WHERE m.effective_to IS NULL
      AND EXISTS (SELECT 1 FROM firm f WHERE f.frn = m.member_frn);

-- Problems found while loading, one row per firm and issue.
CREATE TABLE data_issue (
    frn    TEXT NOT NULL,
    issue  TEXT NOT NULL,
    detail TEXT
);
CREATE INDEX data_issue_frn ON data_issue(frn);

-- Counts recorded by the build for the report. Mostly integers; the
-- onboarded list's source, fetch time and error are text.
CREATE TABLE build_stat (
    key   TEXT PRIMARY KEY,
    value INTEGER NOT NULL
);

-- Obsidian status from the onboarded list (Metabase "Onboarded firms by
-- FRN", or its mock), joined on the trimmed FRN: one row per firm, NONE
-- when the list has no row for it. Empty when no list was loaded
-- (build_stat onboarded_source says why).
CREATE TABLE obsidian_status (
    frn                  TEXT PRIMARY KEY REFERENCES firm(frn),
    status               TEXT NOT NULL,
    firm_count           INTEGER NOT NULL,
    active_adviser_count INTEGER NOT NULL,
    first_signed_up      TEXT
);
-- Onboarded rows whose FRN matches no firm (not IFAs, or not loaded).
CREATE TABLE obsidian_unmatched (
    frn                  TEXT PRIMARY KEY,
    status               TEXT NOT NULL,
    firm_count           INTEGER NOT NULL,
    active_adviser_count INTEGER NOT NULL,
    first_signed_up      TEXT
);

CREATE TABLE seed_extra (
    frn                     TEXT PRIMARY KEY REFERENCES firm(frn),
    linkedin                TEXT,
    year_founded            INTEGER,
    employee_count_estimate INTEGER,
    seed_latitude           REAL,
    seed_longitude          REAL
);

-- Filled from the FCA Register by `build --fca`.
CREATE TABLE firm_name (
    frn            TEXT NOT NULL REFERENCES firm(frn),
    name           TEXT NOT NULL,
    name_type      TEXT,
    effective_from TEXT,
    effective_to   TEXT
);
CREATE INDEX firm_name_frn ON firm_name(frn);

-- Disciplinary history from the FCA Register (collect --extras); one row
-- per record, the register's fields as JSON. No rows: none listed, or not
-- collected (build_stat disciplinary_collected says which).
CREATE TABLE firm_disciplinary (
    frn    TEXT NOT NULL REFERENCES firm(frn),
    detail TEXT NOT NULL
);
CREATE INDEX firm_disciplinary_frn ON firm_disciplinary(frn);

CREATE TABLE firm_permission (
    frn            TEXT NOT NULL REFERENCES firm(frn),
    permission     TEXT NOT NULL,
    status         TEXT,
    effective_from TEXT,
    -- Customer and investment types, and other limitations, as JSON.
    detail         TEXT
);
CREATE INDEX firm_permission_frn ON firm_permission(frn);

CREATE TABLE person (
    irn    TEXT PRIMARY KEY,
    name   TEXT,
    status TEXT,
    -- "Workplace Location 1" on the register: firm name and town.
    workplace_firm     TEXT,
    workplace_location TEXT
);

-- Every role a person holds or held at a firm. Current: effective_to is
-- NULL (or later than the snapshot date).
CREATE TABLE person_role (
    irn              TEXT NOT NULL REFERENCES person(irn),
    frn              TEXT NOT NULL,
    role             TEXT,
    is_client_facing INTEGER NOT NULL DEFAULT 0,
    status           TEXT,
    effective_from   TEXT,
    effective_to     TEXT
);
CREATE INDEX person_role_frn ON person_role(frn);
CREATE INDEX person_role_irn ON person_role(irn);

-- Current roles as at each build (one snapshot per build in which they
-- changed), carried over from the previous database so movements can be
-- found by comparing the latest two.
CREATE TABLE snapshot (
    snapshot_id   INTEGER PRIMARY KEY,
    snapshot_date TEXT NOT NULL,
    source        TEXT NOT NULL
);
CREATE TABLE role_snapshot (
    snapshot_id      INTEGER NOT NULL REFERENCES snapshot(snapshot_id),
    snapshot_date    TEXT NOT NULL,
    irn              TEXT NOT NULL,
    frn              TEXT NOT NULL,
    role             TEXT,
    is_client_facing INTEGER NOT NULL,
    status           TEXT
);
CREATE INDEX role_snapshot_id ON role_snapshot(snapshot_id, irn);

-- Advisers (client-facing people) moving between firms: 'moved' (left one
-- firm and joined another within 90 days), 'joined' or 'left'.
CREATE TABLE movement (
    movement_id    INTEGER PRIMARY KEY,
    detected_at    TEXT NOT NULL,
    irn            TEXT NOT NULL,
    name           TEXT,
    type           TEXT NOT NULL CHECK (type IN ('moved', 'joined', 'left')),
    from_frn       TEXT,
    to_frn         TEXT,
    effective_date TEXT
);
CREATE UNIQUE INDEX movement_key
    ON movement(irn, type, COALESCE(from_frn, ''), COALESCE(to_frn, ''), COALESCE(effective_date, ''));
CREATE INDEX movement_from ON movement(from_frn);
CREATE INDEX movement_to ON movement(to_frn);

-- Per firm, advisers joining and leaving between the latest two snapshots.
-- joined / left include moves (moved_in / moved_out).
CREATE TABLE firm_movement (
    frn          TEXT PRIMARY KEY,
    period_start TEXT NOT NULL,
    period_end   TEXT NOT NULL,
    joined       INTEGER NOT NULL,
    left_firm    INTEGER NOT NULL,
    moved_in     INTEGER NOT NULL,
    moved_out    INTEGER NOT NULL
);

-- FCA Register snapshots (collect --snapshot): per snapshot date, the
-- firms on the register, their permissions and the networks' AR lists.
-- Roles go to snapshot / role_snapshot (source 'fca_snapshot').
CREATE TABLE firm_snapshot (
    snapshot_date    TEXT NOT NULL,
    frn              TEXT NOT NULL,
    name             TEXT,
    status           TEXT,
    authorised_since TEXT,
    PRIMARY KEY (snapshot_date, frn)
);
CREATE TABLE permission_snapshot (
    snapshot_date TEXT NOT NULL,
    frn           TEXT NOT NULL,
    permission    TEXT NOT NULL,
    PRIMARY KEY (snapshot_date, frn, permission)
);
CREATE TABLE ar_snapshot (
    snapshot_date  TEXT NOT NULL,
    network_frn    TEXT NOT NULL,
    member_frn     TEXT NOT NULL,
    is_current     INTEGER NOT NULL,
    effective_from TEXT,
    effective_to   TEXT,
    PRIMARY KEY (snapshot_date, network_frn, member_frn)
);

-- Things worth telling sales about, found by comparing the latest two
-- snapshots (and from the Obsidian list and the events list). Rebuilt by
-- every build. Types: see build::notify.
CREATE TABLE notification (
    id          INTEGER PRIMARY KEY,
    type        TEXT NOT NULL,
    date        TEXT NOT NULL,
    firm_frn    TEXT,
    other_frn   TEXT,
    irn         TEXT,
    title       TEXT NOT NULL,
    detail      TEXT,
    region      TEXT,
    network_frn TEXT,
    event_id    INTEGER REFERENCES event(event_id),
    -- Where it came from: "Mock FCA data, Nov vs Dec snapshot",
    -- "Metabase mock", "Sample events list".
    source      TEXT NOT NULL,
    -- The title (and detail) as JSON parts, each {"text": ...} with "frn",
    -- "irn" or "event" when it names a firm, person or event town that the
    -- page links: [{"text": "Firm A", "frn": "123"}, {"text": " left "}, ...].
    title_parts  TEXT NOT NULL,
    detail_parts TEXT
);
CREATE INDEX notification_type ON notification(type, date);

-- Events from the events list (EVENTS_FILE), placed from the postcode
-- cache; firms within 20 miles are the `event` filter.
CREATE TABLE event (
    event_id  INTEGER PRIMARY KEY,
    name      TEXT NOT NULL,
    date      TEXT NOT NULL,
    town      TEXT,
    postcode  TEXT,
    url       TEXT,
    latitude  REAL,
    longitude REAL
);

CREATE TABLE firm_record (
    frn        TEXT NOT NULL REFERENCES firm(frn),
    endpoint   TEXT NOT NULL,
    fetched_at TEXT NOT NULL,
    json       TEXT NOT NULL,
    PRIMARY KEY (frn, endpoint)
);
"#;
