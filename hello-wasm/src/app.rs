
use core::task::{Context, Poll};
use core::{cell::RefCell};

use alloc::{
    rc::{Rc, Weak},
    vec::Vec,
};
use futures::task::{noop_waker, LocalSpawn, SpawnError};
use futures::StreamExt;
use futures::{stream::FuturesUnordered, task::LocalFutureObj};
use tracing::{debug, instrument};

type Incoming = RefCell<Vec<LocalFutureObj<'static, ()>>>;

#[derive(Default, Debug)]
pub struct App {
    incoming: Rc<Incoming>,
    pool: FuturesUnordered<LocalFutureObj<'static, ()>>,
}

impl App {
    pub fn new() -> Self {
        Self {
            incoming: Rc::new(RefCell::new(Vec::new())),
            pool: FuturesUnordered::new(),
        }
    }

    /// Get a clonable handle to the pool as a [`Spawn`].
    pub fn spawner(&self) -> LocalSpawner {
        LocalSpawner {
            incoming: Rc::downgrade(&self.incoming),
        }
    }

    /// A non blocking function that will run any tasks that are ready
    #[instrument(skip(self))]
    pub fn tick(&mut self) {
        debug!("Ticking...");
        self.run()
    }

    fn run(&mut self) {
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        loop {
            let ex_ret = loop {
                self.drain_incoming();
                // The pool tracks each future and task and ensures the task is polled
                // again when it's associated wake is called. I believe it will also
                // call the waker that I pass in as well. (Context)
                let pool_ret = self.pool.poll_next_unpin(&mut cx);
                if !self.incoming.borrow().is_empty() {
                    continue;
                }
                match pool_ret {
                    Poll::Ready(Some(())) => continue,
                    Poll::Ready(None) => break Poll::Ready(()),
                    Poll::Pending => break Poll::Pending,
                }
            };
            if let Poll::Ready(()) = ex_ret {
                break;
            }
            // We are stalled, we would typically park the thread or go to sleep
            if ex_ret.is_pending() {
                break;
            }
        }
    }

    fn drain_incoming(&mut self) {
        let mut incoming = self.incoming.borrow_mut();
        for task in incoming.drain(..) {
            self.pool.push(task);
        }
    }
}

#[derive(Clone)]
pub struct LocalSpawner {
    incoming: Weak<Incoming>,
}

impl LocalSpawn for LocalSpawner {
    fn spawn_local_obj(&self, future: LocalFutureObj<'static, ()>) -> Result<(), SpawnError> {
        if let Some(incoming) = self.incoming.upgrade() {
            incoming.borrow_mut().push(future);
            Ok(())
        } else {
            Err(SpawnError::shutdown())
        }
    }

    fn status_local(&self) -> Result<(), SpawnError> {
        if self.incoming.upgrade().is_some() {
            Ok(())
        } else {
            Err(SpawnError::shutdown())
        }
    }
}
