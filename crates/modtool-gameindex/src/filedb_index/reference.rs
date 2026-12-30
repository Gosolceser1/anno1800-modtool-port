//! "What the `file.db` of the game as of version 5.5 contains."


/// MD5 of the installed 5.5 `maindata/file.db`.
pub const REFERENCE_MD5: &str = "4e72cc883480ea26b719089537dd6981";
/// Reference counts for the installed 5.5 `maindata/file.db`.
pub const REFERENCE_LIVE_RECORDS: usize = 442_067;
pub const REFERENCE_TOMBSTONES: usize = 606_849;
pub const REFERENCE_RESIDENT_RECORDS: usize = 5_278;
pub const REFERENCE_RESIDENT_BUFFERS: usize = 4;
pub const REFERENCE_ARCHIVES: usize = 38;
pub const REFERENCE_COMPRESSED_RECORDS: usize = 695;
pub const REFERENCE_STORED_RECORDS: usize = 441_372;
pub const REFERENCE_LAST_ARCHIVE_FILE: &str = "maindata/ru_ru0.rda";
/// The archive names in `ArchiveFiles` order, as confirmed by the reference.
pub const REFERENCE_ARCHIVE_ORDER: [&str; 38] = [
    "data0.rda",
    "data1.rda",
    "data2.rda",
    "data3.rda",
    "data4.rda",
    "data5.rda",
    "data6.rda",
    "data7.rda",
    "data8.rda",
    "data9.rda",
    "data10.rda",
    "data11.rda",
    "data12.rda",
    "data13.rda",
    "data14.rda",
    "data15.rda",
    "data16.rda",
    "data17.rda",
    "data18.rda",
    "data19.rda",
    "data20.rda",
    "data21.rda",
    "data22.rda",
    "data23.rda",
    "data24.rda",
    "data25.rda",
    "data26.rda",
    "data27.rda",
    "data28.rda",
    "data29.rda",
    "data30.rda",
    "data31.rda",
    "data32.rda",
    "data33.rda",
    "de_de0.rda",
    "en_us0.rda",
    "fr_fr0.rda",
    "ru_ru0.rda",
];
