use alloc::rc::Rc;
use alloc::boxed::Box;

use tracing::{info, instrument};

use crate::{callbacks::register_callback, waker::SleepFuture};

#[instrument]
pub async fn tick_sleeper() {
    let ticks: u32 = 5;
    let sf = SleepFuture::new(ticks);
    info!("About to go to sleep");
    sf.await;
    info!("I'm well rested and ready to have you call my callback");
    let sf = SleepFuture::new(1);
    sf.await;
    let cb: Rc<Box<dyn Fn()>> = Rc::new(Box::new(||{
        info!("I'm in a callback right now");
    }));
    register_callback(0, cb);
}
