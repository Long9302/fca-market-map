//! SQLite schema for data/market.sqlite.

pub const SCHEMA: &str = r#"
CREATE TABLE firm (
    frn                    TEXT PRIMARY KEY,
    name                   TEXT,
    status                 TEXT,
    type                   TEXT,
    network_name           TEXT,
    companies_house_number TEXT,
    is_network             INTEGER NOT NULL DEFAULT 0,
    is_directly_authorised INTEGER,
    -- 1 active, 0 closed (or a seed firm with no status), NULL unknown
    -- (network stubs not in the seed). Treat NULL as active.
    is_active              INTEGER,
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
    -- 1 if the firm is in scope: a seed firm listing all of ADVISORY,
    -- RETIREMENT_PLANNING and INVESTMENT among its services, or a network
    -- stub (the seed lists no services for those). Out-of-scope firms stay
    -- in the database but are hidden by default.
    in_scope               INTEGER NOT NULL DEFAULT 1,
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

CREATE TABLE firm_service (
    frn     TEXT NOT NULL REFERENCES firm(frn),
    service TEXT NOT NULL,
    PRIMARY KEY (frn, service)
);

CREATE TABLE network_member (
    network_frn    TEXT NOT NULL REFERENCES firm(frn),
    member_frn     TEXT NOT NULL REFERENCES firm(frn),
    status         TEXT,
    effective_from TEXT,
    link_source    TEXT NOT NULL,
    PRIMARY KEY (network_frn, member_frn)
);
CREATE INDEX network_member_member ON network_member(member_frn);

-- Problems found while loading, one row per firm and issue.
CREATE TABLE data_issue (
    frn    TEXT NOT NULL,
    issue  TEXT NOT NULL,
    detail TEXT
);
CREATE INDEX data_issue_frn ON data_issue(frn);

-- Counts recorded by the build for the report.
CREATE TABLE build_stat (
    key   TEXT PRIMARY KEY,
    value INTEGER NOT NULL
);

CREATE TABLE seed_extra (
    frn                     TEXT PRIMARY KEY REFERENCES firm(frn),
    linkedin                TEXT,
    year_founded            INTEGER,
    employee_count_estimate INTEGER,
    seed_latitude           REAL,
    seed_longitude          REAL
);

-- Filled by later steps (FCA Register API). Empty for now.
CREATE TABLE firm_name (
    frn            TEXT NOT NULL REFERENCES firm(frn),
    name           TEXT NOT NULL,
    name_type      TEXT,
    effective_from TEXT,
    effective_to   TEXT
);
CREATE INDEX firm_name_frn ON firm_name(frn);

CREATE TABLE firm_permission (
    frn            TEXT NOT NULL REFERENCES firm(frn),
    permission     TEXT NOT NULL,
    status         TEXT,
    effective_from TEXT
);
CREATE INDEX firm_permission_frn ON firm_permission(frn);

CREATE TABLE person (
    irn    TEXT PRIMARY KEY,
    name   TEXT,
    status TEXT
);

CREATE TABLE person_role (
    irn            TEXT NOT NULL REFERENCES person(irn),
    frn            TEXT NOT NULL REFERENCES firm(frn),
    role           TEXT,
    status         TEXT,
    effective_from TEXT,
    effective_to   TEXT
);
CREATE INDEX person_role_frn ON person_role(frn);

CREATE TABLE firm_record (
    frn        TEXT NOT NULL REFERENCES firm(frn),
    endpoint   TEXT NOT NULL,
    fetched_at TEXT NOT NULL,
    json       TEXT NOT NULL,
    PRIMARY KEY (frn, endpoint)
);
"#;
