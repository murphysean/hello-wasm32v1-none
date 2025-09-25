use alloc::rc::Rc;
use core::{
    cell::RefCell, pin::Pin, task::{Context, Poll, Waker}
};

use crate::callbacks::register_sleep_waker;

type WrappedWaker = Rc<RefCell<Option<Waker>>>;

pub struct SleepFuture {
    duration: u32,
    waker: WrappedWaker,
}

impl SleepFuture{
    pub fn new(duration: u32) -> Self{
        Self{
            duration,
            waker: Rc::new(RefCell::new(None))
        }
    }
}

impl Future for SleepFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if self.waker.borrow().is_none(){
            self.waker.borrow_mut().replace(cx.waker().clone());
            register_sleep_waker(self.duration, self.waker.clone());
            return Poll::Pending
        }
        Poll::Ready(())
    }
}
