//! The kernels are sound WGSL that asks for no more than every card with WebGPU has.

use bidcad_raytrace_gpu::{Kernel, shader};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{AddressSpace, TypeInner};

/// What WebGPU promises on every card.
const STORAGE_BUFFERS: usize = 8;
const GROUP_BYTES: u32 = 16_384;

#[test]
fn every_kernel_is_sound_on_every_card() {
    let mut names = std::collections::HashSet::new();
    for k in Kernel::ALL {
        for (living, copies) in [(false, false), (true, false), (false, true), (true, true)] {
            let text = shader(k, living, copies);
            let module = naga::front::wgsl::parse_str(&text).unwrap_or_else(|e| panic!("{k:?} {}", e.emit_to_string(&text)));
            // No optional feature: none is asked for in the text either. (Packing half floats is in WGSL itself.)
            assert!(!text.contains("enable "));
            let info = Validator::new(ValidationFlags::all(), Capabilities::SHADER_FLOAT16_IN_FLOAT32).validate(&module);
            let info = info.unwrap_or_else(|e| panic!("{k:?} {}", e.emit_to_string(&text)));
            assert!(!module.entry_points.is_empty());
            for (i, entry) in module.entry_points.iter().enumerate() {
                // The page finds the programs of all files by name.
                assert!(living || copies || names.insert(entry.name.clone()), "{k:?} {} is there twice", entry.name);
                let used = info.get_entry_point(i);
                let of = |space: fn(&AddressSpace) -> bool| {
                    module.global_variables.iter().filter(move |(h, v)| !used[*h].is_empty() && space(&v.space)).map(|(_, v)| v)
                };
                let buffers = of(|s| matches!(s, AddressSpace::Storage { .. })).count();
                assert!(buffers <= STORAGE_BUFFERS, "{k:?} {} {buffers}", entry.name);
                let bytes: u32 = of(|s| *s == AddressSpace::WorkGroup).map(|v| module.types[v.ty].inner.size(module.to_ctx())).sum();
                assert!(bytes <= GROUP_BYTES, "{k:?} {} {bytes}", entry.name);
                assert!(entry.workgroup_size.iter().product::<u32>() <= 256);
            }
            assert!(module.types.iter().all(|(_, t)| !matches!(t.inner, TypeInner::Scalar(naga::Scalar { width: 8, .. }))));
        }
    }
}
