//! Anno 1800: the names of the properties of what can work. The exe asks an object for them by number (0x140c0fe70 and
//! 0x140d569a0); its table of all names by number is that of 0x140340640, which goes through all of them.
use crate::operands::{place, written};
use crate::program::Program;

/// Factory7 and four others: one test after the other, each with its number after "ba".
const TESTS: &str = "488b01ba????????41b001488bd9ff50184885c07559\
    488b03ba????????41b001488bcbff50184885c07543\
    488b03ba????????41b001488bcbff50184885c0752d\
    488b03ba????????41b001488bcbff50184885c07517\
    488b03ba????????41b001488bcb4883c4205b48ff6018";
/// The shipyard and the workforce connector.
const OTHERS: &str = "ba????????41ffd1488b4f0841b0014c8be8488b114c8b4a18ba????????41ffd1";
/// The table is loaded, the number compared with how many there are, and the name taken at 8 x number.
const TABLE: &str = "4c8d3d????????660f1f440000488bc648892d????????81ff????????0f8d????????\
    48833d????????10480f4305????????4088284863c7498b14c7";

/// In lower case, as the tags of `cfg::Node` are.
pub(super) fn names(program: &Program) -> Result<Vec<String>, String> {
    read(program).ok_or_else(|| "NOT FOUND: the names of the properties of what can work".into())
}

fn read(program: &Program) -> Option<Vec<String>> {
    let first = written(program, 0x1_40C0_FE76, TESTS, [4, 26, 48, 70, 92])?;
    let others = written(program, 0x1_40D5_6A19, OTHERS, [1, 26])?;
    let (at, code) = program.located(0x1_4034_0663, TABLE)?;
    let table = place(at, &code, 7, 7)?;
    let count = u32::from_le_bytes(code.get(25..29)?.try_into().ok()?);
    let name = |number: [u8; 4]| {
        let number = Some(u32::from_le_bytes(number)).filter(|&own| own < count)?;
        let name = u64::from_le_bytes(program.exactly(table + 8 * u64::from(number))?);
        Some(program.text(name)?.to_lowercase())
    };
    first.into_iter().chain(others).map(name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only where the game is installed.
    #[test]
    fn the_exe_names_them() {
        let path = "C:/Program Files (x86)/Steam/steamapps/common/Anno 1800/Bin/Win64/Anno1800.exe";
        let Ok(program) = Program::open(path.as_ref()) else { return };
        let found = names(&program).unwrap();
        assert_eq!(
            found.join(" "),
            "factory7 powerplant monument heatprovider bufffactory shipyard workforceconnector"
        );
    }
}
