//! The judged piece's test program, built with the memory checker, this
//! piece still C, linked with other choices among the other pieces' Rust
//! and their C ([`crate::checked_build::OtherPieces`]): with every one as
//! its C, then with one of them alone as Rust. It is asked only after a
//! check with the checker failed with the pieces as they stand.
//!
//! Every C file is compiled once, for the first of these programs; each
//! further one takes its compiled parts, so what a try costs is a link and
//! the run.

use crate::checked_build::{OtherPieces, Ran};
use crate::confine::Confinement;
use crate::deps::{self, Input};
use crate::exec::Runner;
use crate::perf::build::{self, AfterLink, Compile, Hashed, How};
use crate::repeat::Repeats;
use crate::sanitizers_rust::End;
use crate::{build_driver_with, Base, FileArgs};
use harness_core::deps::DependencyKind;
use harness_core::error::Error;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// What [`Relinked`] builds from and runs with: the judge's own.
pub(crate) struct Relinked<'a> {
    pub runner: &'a Runner,
    pub confined: &'a Confinement<'a>,
    pub base: &'a Base,
    pub repeats: &'a Repeats,
    /// The test program, and how it is compiled.
    pub driver: &'a Path,
    pub driver_args: &'a FileArgs,
    /// This piece's own C files.
    pub own_c: &'a [PathBuf],
    /// The other pieces as the failed run linked them.
    pub as_they_stand: &'a [Input],
    /// The same pieces, each as its C.
    pub as_c: &'a dyn Fn() -> Result<Vec<Input>, Error>,
    /// The checker's flags.
    pub cflags: &'a [String],
    /// The piece's build folder.
    pub build: &'a Path,
    /// Filled by the first program built.
    pub kept: RefCell<Kept>,
}

/// What the first program leaves for the next ones.
#[derive(Default)]
pub(crate) struct Kept {
    as_c: Vec<Input>,
    /// `(C file, its compiled part)`.
    objects: Vec<(PathBuf, Hashed)>,
    folder: Option<PathBuf>,
}

impl Relinked<'_> {
    /// Remove the compiled parts kept for the search.
    pub(crate) fn done(self) -> Result<(), Error> {
        match self.kept.into_inner().folder {
            Some(dir) => std::fs::remove_dir_all(&dir).map_err(|e| Error::io(&dir, e)),
            None => Ok(()),
        }
    }

    /// The other pieces as their C, `rust` alone as its Rust.
    fn inputs(&self, rust: Option<&str>) -> Vec<Input> {
        let of = |name: &str| {
            (self.as_they_stand.iter()).find(|i| i.dependency.unit == name && is_rust(i))
        };
        self.kept
            .borrow()
            .as_c
            .iter()
            .map(|c| {
                let name = c.dependency.unit.as_str();
                (Some(name) == rust)
                    .then(|| of(name))
                    .flatten()
                    .unwrap_or(c)
                    .clone()
            })
            .collect()
    }
}

fn is_rust(input: &Input) -> bool {
    input.dependency.kind == DependencyKind::Rust
}

impl OtherPieces for Relinked<'_> {
    fn as_rust(&self) -> Vec<String> {
        self.as_they_stand
            .iter()
            .filter(|i| is_rust(i))
            .map(|i| i.dependency.unit.clone())
            .collect()
    }

    fn run(&self, rust: Option<&str>) -> Result<Option<Ran>, Error> {
        if self.kept.borrow().as_c.is_empty() {
            self.kept.borrow_mut().as_c = (self.as_c)()?;
        }
        let mut inputs = vec![self.driver.to_path_buf()];
        inputs.extend(self.own_c.iter().cloned());
        inputs.extend(deps::link_paths(&self.inputs(rust)));
        let bin = self.build.join(match rust {
            None => "drv_c_san_all",
            Some(_) => "drv_c_san_one",
        });
        let first = self.kept.borrow().folder.is_none();
        let kept_of = |c: &Path| {
            let kept = self.kept.borrow();
            let found = kept.objects.iter().find(|(of, _)| of == c);
            found.map(|(_, object)| Hashed {
                path: object.path.clone(),
                digest: object.digest.clone(),
            })
        };
        let compile = Compile {
            runner: self.runner,
            cflags: self.cflags,
            strict: false,
        };
        let how = How {
            prebuilt: &kept_of,
            workers: crate::pool::build_workers(),
            objects_after: match first {
                true => AfterLink::Keep,
                false => AfterLink::Remove,
            },
        };
        let built = build_driver_with(
            &compile,
            self.base,
            self.driver,
            self.driver_args,
            &bin,
            &inputs,
            &how,
        )?;
        let Ok(objects) = built else {
            return Ok(None);
        };
        if first {
            let mut kept = self.kept.borrow_mut();
            // One per C file, in the inputs' order; the last is the judge's
            // own small file, which every program compiles for itself.
            let sources = inputs.into_iter().filter(|p| build::is_c_source(p));
            kept.objects = sources.zip(objects).collect();
            kept.folder = Some(build::object_folder(&bin)?);
        }
        let (check, run) = crate::sanitizer_check(self.runner, self.confined, &bin, self.repeats)?;
        Ok(Some(Ran {
            check,
            end: End::of(&run),
            program: bin,
        }))
    }
}
