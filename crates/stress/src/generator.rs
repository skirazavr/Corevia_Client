//! Realistic synthetic B2B data generator for Corevia stress testing.
//!
//! Produces plausible European companies, VAT IDs, registration numbers, products,
//! leads, quotes, notes, and chat messages using a lightweight deterministic
//! SplitMix64 PRNG so runs are reproducible and require zero extra crates.

use corevia_core::clients::ClientFormInput;
use corevia_core::companies::CompanyFormInput;
use corevia_core::growth::CreateLeadInput;
use corevia_core::products::ProductFormInput;

/// Lightweight SplitMix64 PRNG for deterministic or time-seeded load generation.
#[derive(Debug, Clone)]
pub struct FastRng {
    state: u64,
}

impl FastRng {
    /// Creates a new generator initialized with `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed },
        }
    }

    /// Returns the next pseudorandom `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Returns a pseudorandom index in `0..upper`.
    pub fn usize_below(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            0
        } else {
            (self.next_u64() as usize) % upper
        }
    }

    /// Picks a random element from a non-empty slice.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.usize_below(items.len())]
    }
}

const COMPANY_PREFIXES: &[&str] = &[
    "Nordic", "Baltic", "Alpine", "Vistula", "Rhein", "Danube", "Aurora", "Vanguard",
    "Meridian", "Vertex", "Helios", "Solstice", "Kestrel", "Orion", "Cobalt", "Timberline",
    "Stratos", "Aether", "Polaris", "Atlas",
];

const COMPANY_CORES: &[&str] = &[
    "Logistics", "Industries", "Dynamics", "Components", "Systems", "Robotics",
    "Supply", "Packaging", "Photonics", "Materials", "Solutions", "Trading",
    "Engineering", "Manufacturing", "Precision", "Energy",
];

const LEGAL_FORMS: &[&str] = &["GmbH", "Sp. z o.o.", "UAB", "B.V.", "s.r.o.", "AG", "OÜ"];

const COUNTRIES: &[(&str, &str, &str, &str)] = &[
    ("Germany", "DE", "Berlin", "+49 30"),
    ("Poland", "PL", "Warsaw", "+48 22"),
    ("Lithuania", "LT", "Vilnius", "+370 5"),
    ("Netherlands", "NL", "Rotterdam", "+31 10"),
    ("Czechia", "CZ", "Prague", "+420 2"),
    ("Austria", "AT", "Vienna", "+43 1"),
    ("Estonia", "EE", "Tallinn", "+372 6"),
    ("Belarus", "BY", "Minsk", "+375 17"),
];

const FIRST_NAMES: &[&str] = &[
    "Lukas", "Anna", "Marek", "Elena", "Tomas", "Sofia", "Henrik", "Katarina",
    "Dmitry", "Nadia", "Jan", "Marta", "Viktor", "Klara", "Stefan", "Olga",
];

const LAST_NAMES: &[&str] = &[
    "Weber", "Nowak", "Kazlauskas", "Vogel", "Kowalski", "Novak", "Lindqvist",
    "Bauer", "Sokolov", "de Vries", "Petrov", "Muller", "Tamm", "Horvat",
];

const PRODUCT_CATALOG: &[(&str, &str, f64)] = &[
    ("Industrial CNC Spindle 4.5kW", "Machinery", 1450.00),
    ("Hydraulic Servo Valve HV-200", "Hydraulics", 385.50),
    ("Precision Linear Rail 1500mm", "Automation", 210.00),
    ("PLC Control Module CM-8X", "Electronics", 690.00),
    ("Stainless Steel Flange DN80", "Components", 44.90),
    ("Optical Proximity Sensor S12", "Sensors", 68.00),
    ("Variable Frequency Drive 7.5kW", "Drives", 890.00),
    ("Thermal Imaging Camera Core-T", "Diagnostics", 2150.00),
    ("Pneumatic Actuator PA-63", "Pneumatics", 128.40),
    ("High-Torque Stepper Motor N34", "Automation", 174.00),
    ("DIN-Rail Power Supply 480W", "Electronics", 115.00),
    ("Heavy-Duty Pallet Wrap 23um", "Packaging", 19.50),
    ("Fiber Laser Protective Lens", "Optics", 92.00),
    ("Smart Energy Meter 3-Phase", "Energy", 245.00),
    ("Enterprise Maintenance SLA (Q)", "Services", 1200.00),
];

const LEAD_SOURCES: &[&str] = &["website", "referral", "exhibition", "partner", "cold_outreach"];

const CHAT_SNIPPETS: &[&str] = &[
    "Checked the latest invoice batch — all numbers align with the signed quote.",
    "Client confirmed delivery slot for next Tuesday morning.",
    "Can you verify the VAT rate on the Berlin shipment before closing the deal?",
    "Uploaded updated customs declaration and verified payment status.",
    "Follow-up call completed, moving opportunity to the next pipeline stage.",
];

/// Builds a realistic seller company payload for initial bootstrap.
pub fn realistic_seller_company(run_tag: &str) -> CompanyFormInput {
    CompanyFormInput {
        name: format!("Corevia Stress Holdings GmbH [{run_tag}]"),
        registration_address: "Friedrichstrasse 114A, 10117 Berlin, Germany".to_string(),
        registration_number: format!("HRB-{run_tag}"),
        vat_id: "DE298471625".to_string(),
        country: "Germany".to_string(),
        phone: "+49 30 5550192".to_string(),
        email: "finance@corevia-stress.example".to_string(),
        signatory: "Dr. Lukas Weber".to_string(),
        bank_name: "Deutsche Handelsbank AG".to_string(),
        bank_account: "DE89370400440532013000".to_string(),
        bank_address: "Taunusanlage 12, Frankfurt am Main".to_string(),
        bic: "COBADEFFXXX".to_string(),
    }
}

/// Builds a realistic B2B client entry tagged with `run_tag` and index `idx`.
pub fn realistic_client(rng: &mut FastRng, run_tag: &str, idx: usize) -> ClientFormInput {
    let prefix = rng.pick(COMPANY_PREFIXES);
    let core = rng.pick(COMPANY_CORES);
    let legal = rng.pick(LEGAL_FORMS);
    let (country, vat_prefix, city, phone_prefix) = *rng.pick(COUNTRIES);
    let first = rng.pick(FIRST_NAMES);
    let last = rng.pick(LAST_NAMES);
    let num = 100_000 + (rng.next_u64() % 899_999);
    let vat_num = 100_000_000 + (rng.next_u64() % 899_999_999);

    ClientFormInput {
        name: format!("{prefix} {core} {legal} #{idx:03} [{run_tag}]"),
        vat_id: format!("{vat_prefix}{vat_num}"),
        registration_number: format!("REG-{run_tag}-{idx:04}-{num}"),
        country: country.to_string(),
        address: format!("Industrial Park {}, Building {}, {city}, {country}", (idx % 40) + 1, (idx % 9) + 1),
        email: format!("procurement.{idx}.{run_tag}@client-stress.example"),
        phone: format!("{phone_prefix} {:03} {:04}", (num % 900) + 100, (num / 100) % 10_000),
        signatory: format!("{first} {last}"),
    }
}

/// Builds a realistic catalog product tagged with `run_tag` and index `idx`.
pub fn realistic_product(rng: &mut FastRng, run_tag: &str, idx: usize) -> ProductFormInput {
    let (base_name, category, base_price) = PRODUCT_CATALOG[idx % PRODUCT_CATALOG.len()];
    let variance = 0.85 + ((rng.next_u64() % 35) as f64 / 100.0);
    let price = ((base_price * variance) * 100.0).round() / 100.0;

    ProductFormInput {
        name: format!("{base_name} v{} [{run_tag}]", (idx / PRODUCT_CATALOG.len()) + 1),
        sku: format!("STR-{run_tag}-{idx:04}"),
        default_price_raw: format!("{price:.2}"),
        currency: "EUR".to_string(),
        category: category.to_string(),
        description: format!("Stress-test catalog item #{idx} in category {category}"),
    }
}

/// Builds a realistic inbound/manual lead payload.
pub fn realistic_lead(rng: &mut FastRng, run_tag: &str, worker_id: usize, seq: usize) -> CreateLeadInput {
    let prefix = rng.pick(COMPANY_PREFIXES);
    let core = rng.pick(COMPANY_CORES);
    let first = rng.pick(FIRST_NAMES);
    let last = rng.pick(LAST_NAMES);
    let source = rng.pick(LEAD_SOURCES);
    let expected = 1500.0 + ((rng.next_u64() % 45_000) as f64);

    CreateLeadInput {
        title: format!("Q4 Supply Inquiry — {prefix} {core} [{run_tag}-w{worker_id}-{seq}]"),
        contact_name: Some(format!("{first} {last}")),
        company_name: Some(format!("{prefix} {core} Group")),
        email: Some(format!("lead.w{worker_id}.{seq}.{run_tag}@prospect.example")),
        phone: Some(format!("+49 170 {:07}", rng.next_u64() % 10_000_000)),
        source: Some((*source).to_string()),
        stage: "NEW".to_string(),
        expected_value: expected,
        currency: "EUR".to_string(),
        notes: Some(format!("Generated by stress worker #{worker_id} (seq {seq})")),
    }
}

/// Picks a realistic internal chat message body.
pub fn realistic_chat_message(rng: &mut FastRng, worker_id: usize, seq: usize) -> String {
    let body = rng.pick(CHAT_SNIPPETS);
    format!("[w{worker_id}#{seq}] {body}")
}
