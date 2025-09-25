use anyhow::Result;
use wasmtime::*;

struct MyState {
    ticks_remaining: u32,
    ptr: u32,
}

fn main() -> Result<()> {
    // Modules can be compiled through either the text or binary format
    let engine = Engine::default();
    let module = Module::from_file(&engine, "my.wasm")?;

    let my_state = MyState {
        ticks_remaining: 0,
        ptr: 0,
    };
    // All wasm objects operate within the context of a "store". Each
    // `Store` has a type parameter to store host-specific data
    let mut store = Store::new(&engine, my_state);

    // Host functionality can be arbitrary Rust functions and is provided
    // to guests through a `Linker`.
    let mut linker = Linker::new(&engine);
    linker.func_wrap(
        "env",
        "log",
        |mut caller: Caller<'_, MyState>, ptr: u32, len: u32| {
            let mem = match caller.get_export("memory") {
                Some(Extern::Memory(mem)) => mem,
                _ => return,
            };
            let data = mem.data(&caller);
            let slice = &data[ptr as usize..(ptr + len) as usize];
            let s = std::str::from_utf8(slice).unwrap();
            println!("WebAssembly: {}", s);
        },
    )?;

    linker.func_wrap(
        "env",
        "register_sleep_waker",
        |mut caller: Caller<'_, MyState>, duration: u32, waker: u32| {
            //TODO Multiple Futures?
            caller.data_mut().ticks_remaining = duration;
            caller.data_mut().ptr = waker;
        },
    )?;

    linker.func_wrap(
        "env",
        "register_gen_callback",
        |mut caller: Caller<'_, MyState>, handle: u32, cb: u32| {
            //TODO
            println!("GEN CALLBACK REGISTERED");
        },
    )?;

    let instance = linker.instantiate(&mut store, &module)?;
    // let instance = Instance::new(&mut store, &module, &imports)?;

    let create = instance.get_typed_func::<(), u32>(&mut store, "create")?;
    let tick = instance.get_typed_func::<u32, ()>(&mut store, "tick")?;
    let destroy = instance.get_typed_func::<u32, ()>(&mut store, "destroy")?;

    //Callbacks
    let execute_callback = instance.get_typed_func::<u32, ()>(&mut store, "execute_gen_callback")?;
    let wake = instance.get_typed_func::<u32, ()>(&mut store, "wake")?;

    //Greet call
    let greet = instance.get_typed_func::<(u32, u32), ()>(&mut store, "greet")?;

    //Alloc calls
    let alloc = instance.get_typed_func::<u32, u32>(&mut store, "alloc")?;
    let free = instance.get_typed_func::<(u32, u32), ()>(&mut store, "free")?;

    // And finally we can call the wasm!
    {
        let offset = alloc.call(&mut store, 4)?;
        let name = "Sean".as_bytes();
        let size: u32 = name.len() as u32;
        let memory = instance.get_memory(&mut store, "memory").unwrap();
        let data = memory.data_mut(&mut store);
        let slice = &mut data[offset as usize..(offset + size) as usize];
        slice.copy_from_slice(name);
        greet.call(&mut store, (offset, size))?;
        free.call(&mut store, (offset, size))?;
    }

    /*
    {
        #[repr(C)]
        struct SimpleStruct {
            i: i32,
            f: f32,
        }
        let ss = SimpleStruct { i: 10, f: 22.2_f32 };
        let offset = alloc.call(&mut store, size_of::<SimpleStruct>() as u32)?;
        let memory = instance.get_memory(&mut store, "memory").unwrap();
        let data = memory.data_mut(&mut store);
        let slice =
            &mut data[offset as usize..(offset + size_of::<SimpleStruct>() as u32) as usize];
        unsafe {
            core::ptr::copy(
                core::ptr::from_ref(&ss),
                slice.as_mut_ptr() as *mut SimpleStruct,
                1,
            )
        };
        run.call(&mut store, offset)?;
    }
    */

    {
        let app = create.call(&mut store, ())?;
        for i in 0..10 {
            tick.call(&mut store, app)?;
            if store.data().ticks_remaining > 0 {
                store.data_mut().ticks_remaining -= 1;
            }
            if store.data().ticks_remaining == 0 && store.data().ptr != 0 {
                let ptr = store.data().ptr;
                wake.call(&mut store, ptr)?;
                store.data_mut().ptr = 0;
            }
        }
        destroy.call(&mut store, app)?;
    }

    Ok(())
}
