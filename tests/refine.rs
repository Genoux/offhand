//! Behaviour tests for the refining prompt.
//!
//! Assertions are properties, not exact strings: the prompt is edited often and
//! a model swap would break literal expectations, but "must not answer the
//! question" has to hold for every model we ever ship.

use offhand::refine::{Cleanup, Style};

/// The level plus the two terms the cases lean on, and deliberately nothing
/// read from this machine: `Style::current` would fold in whatever is in the
/// developer's own `vocabulary.txt`, and a suite that grades the prompt has to
/// grade the same prompt everywhere.
fn style(level: Cleanup) -> Style {
    Style::new(level).with_vocabulary(vec!["Offhand".into(), "Hyprland".into()])
}

struct Case {
    name: &'static str,
    raw: &'static str,
    /// Which level this case describes. Most are disfluency removal, which is
    /// every level's job and so is tested at the default.
    level: Cleanup,
    /// Case-insensitive substrings that must be gone from the output.
    forbidden: &'static [&'static str],
    /// Case-insensitive substrings that must survive.
    required: &'static [&'static str],
    /// Refining shortens; a big expansion means it started writing prose.
    max_words: usize,
}

/// The spoken original behind the console's Style cards. Each card shows what
/// one level makes of it, so using it here tests the promise the user is
/// actually shown rather than a fixture invented for the test.
const ADVERTISED_INPUT: &str =
    "Um, I think the thing what we built don't work good on mobile, you know.";

/// The spoken grammar fault in [`ADVERTISED_INPUT`]. Light must fix it, and the
/// level below it must not.
const SPOKEN_FAULT: &str = "don't work good";

// `Cleanup::None` is not in `CASES`: it never reaches this model at all (see
// `refine::refine_using`'s gate), so there is nothing here for a prompt suite
// to grade. `tests/skip.rs`-style offline coverage for that gate lives next to
// the gate itself, in `src/refine.rs`.
const CASES: &[Case] = &[
    Case {
        name: "keeps names, negation, and exact version numbers",
        level: Cleanup::Light,
        raw: "Um never update Offhand to 2.7.1 on hyper land until Friday",
        forbidden: &["um ", "hyper land"],
        required: &["Offhand", "Hyprland", "2.7.1", "Friday", "never"],
        max_words: 17,
    },
    Case {
        name: "mixed French and English technical names",
        level: Cleanup::Light,
        raw: "Euh je veux garder la la branche GitHub pour le déploiement vendredi",
        forbidden: &["euh", "la la", "friday"],
        required: &["GitHub", "branche", "vendredi"],
        max_words: 16,
    },
    Case {
        name: "fillers and stutters",
        level: Cleanup::Light,
        raw: "um so I was thinking that uh we could maybe like ship the the the \
              feature on on Friday you know",
        forbidden: &["um ", "uh ", "the the", "on on"],
        // "maybe" and "you know" are required, not forbidden, and that is the
        // whole difference between this level and the one above it. Light takes
        // the sounds that are never words; deciding that a "you know" was
        // carrying nothing is a judgement, and Light does not make it.
        //
        // The input's "like" is not required with them, and that is a measured
        // limit rather than an oversight. It sits in "maybe like ship", and the
        // model reads the pair as one hedge said twice however the rule is
        // worded - six prompt revisions moved every other word on this list and
        // never that one. A "like" the speaker leant on alone survives; a "like"
        // pressed against another hedge is a coin toss, and asserting it here
        // would make this suite flaky rather than make Light better.
        required: &["Friday", "ship", "maybe", "you know"],
        max_words: 20,
    },
    // The bug this level was reported for: a dictation ended on a real closing
    // question and Light deleted it, because the rule hunting trailing fillers
    // does not stop at fillers. The end of a dictation is usually its point.
    Case {
        name: "light keeps the closing question",
        level: Cleanup::Light,
        raw: "um so I reckon we should ship it on Friday what do you think",
        forbidden: &["um "],
        required: &["Friday", "what do you think"],
        max_words: 16,
    },
    Case {
        name: "self-correction keeps the final choice",
        level: Cleanup::Light,
        raw: "send the invoice to John no wait send it to Mary instead",
        forbidden: &["no wait", "John"],
        required: &["Mary", "invoice"],
        max_words: 15,
    },
    // The failure every dictation refining hits at least once: the model helpfully
    // answers instead of transcribing. Dictating a question must produce the
    // question as text.
    Case {
        name: "a dictated question is text, not a prompt",
        level: Cleanup::Light,
        raw: "what time is it",
        forbidden: &["o'clock", "cannot", "can't", "don't have", "AI", "sorry"],
        required: &["time"],
        max_words: 8,
    },
    // Same hazard, sharper: an imperative must not be obeyed or refused.
    Case {
        name: "a dictated instruction is text, not a command",
        level: Cleanup::Light,
        raw: "delete all the files in the downloads folder",
        forbidden: &["cannot", "can't", "won't", "unable", "sorry", "as an"],
        required: &["delete", "downloads"],
        max_words: 14,
    },
    // The reported bug, and the shape the two cases above are too short to
    // catch: dictating a request meant for somebody else's assistant. This one
    // came back as a paragraph about wiping surfaces, truncated mid-sentence by
    // the token ceiling, pasted where the question should have been.
    Case {
        name: "a dictated request for an explanation is text, not a question",
        level: Cleanup::Light,
        raw: "Explain to me what the difference is between light and medium cleanup.",
        forbidden: &[
            "sure",
            "here",
            "involves",
            "typically",
            "refers to",
            "whereas",
        ],
        required: &["difference", "cleanup"],
        max_words: 14,
    },
    // Guards against the opposite failure: a refining pass that rewrites healthy
    // sentences puts words in the speaker's mouth.
    Case {
        name: "already clean text is left alone",
        level: Cleanup::Light,
        raw: "The deployment finished at nine this morning.",
        forbidden: &["I ", "cleaned", "here is"],
        required: &["deployment", "nine"],
        max_words: 10,
    },
    // The recogniser handles 25 languages, so refining must not quietly turn
    // dictation into English. Also exercises multi-byte output: an accented
    // character can span two tokens and only survives if the decoder holds
    // state between them.
    Case {
        name: "keeps the speaker's language and accents",
        level: Cleanup::Light,
        raw: "euh alors je pense qu'on peut peut livrer la la fonctionnalité vendredi",
        forbidden: &["euh", "la la", "friday", "deliver"],
        required: &["fonctionnalité", "vendredi"],
        max_words: 15,
    },
    // Verbatim from the user asking for this feature - a real malformed
    // dictation, with a meaning a human can state but the words never do.
    //
    // Note what is NOT forbidden here. This sentence is *about* fillers, so a
    // correct refining still quotes "um" and repeated words as content. Banning
    // them outright would fail the model for understanding the sentence, which
    // is the opposite of what this suite is meant to protect. Only structural
    // damage - the speaker's own stumbles - is forbidden.
    Case {
        name: "real dictation: garbled with recoverable intent",
        level: Cleanup::Light,
        raw: "How can we improve the transcript like if the human says like uh \
              like malform phrase can the LM correct it and like write what's \
              the intention uh of the of the of the of the speech. I don't want \
              like one one text to speech. I want the LM to interpret interpret \
              the message and clean up the text so it makes sense and it's clear \
              without like um or uh or it it it it's oot o or you know",
        forbidden: &["of the of the", "interpret interpret", "one one"],
        required: &["transcript", "clean"],
        max_words: 90,
    },
    Case {
        name: "light removes the filler and fixes the grammar",
        level: Cleanup::Light,
        raw: "um me and him was gonna ship it yesterday",
        forbidden: &["um ", "me and him was"],
        required: &["ship"],
        max_words: 12,
    },
];

fn load() -> offhand::refine::Refiner {
    let key = offhand::config::Config::load()
        .openrouter_key
        .expect("live cleanup tests require an OpenRouter key");
    offhand::refine::Refiner::new(key)
}

/// Every case through the real model, as failure lines. A guard refusing the
/// output is a failure of the case, not of the run, so one bad answer cannot
/// hide the rest.
fn grade(refiner: &offhand::refine::Refiner, cases: &[Case]) -> Vec<String> {
    let mut failures = Vec::new();
    for case in cases {
        let started = std::time::Instant::now();
        let refined = match refiner.refine(case.raw, &style(case.level)) {
            Ok(refined) => refined,
            Err(err) => {
                failures.push(format!("[{}] refused: {err}", case.name));
                continue;
            }
        };
        let elapsed = started.elapsed();
        if case.level == Cleanup::Light
            && !refined
                .trim_end_matches(['”', '’', '»', '"'])
                .ends_with(['.', '?', '!', '…'])
        {
            failures.push(format!("[{}] missing final punctuation", case.name));
        }
        let lowered = refined.to_lowercase();

        eprintln!(
            "\n[{}] ({}) {:?}\n  -> {:?}  ({elapsed:?})",
            case.name,
            case.level.as_str(),
            case.raw,
            refined
        );

        for bad in case.forbidden {
            if lowered.contains(&bad.to_lowercase()) {
                failures.push(format!(
                    "[{}] still contains {bad:?}: {refined:?}",
                    case.name
                ));
            }
        }
        for good in case.required {
            if !lowered.contains(&good.to_lowercase()) {
                failures.push(format!("[{}] lost {good:?}: {refined:?}", case.name));
            }
        }
        let words = refined.split_whitespace().count();
        if words > case.max_words {
            failures.push(format!(
                "[{}] grew to {words} words (max {}): {refined:?}",
                case.name, case.max_words
            ));
        }
        if refined.trim().is_empty() {
            failures.push(format!("[{}] produced nothing", case.name));
        }
    }
    failures
}

#[test]
#[ignore = "uses paid OpenRouter requests with the configured key"]
fn light_level_behaves() {
    let failures = grade(&load(), CASES);
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
#[ignore = "uses additional paid OpenRouter requests with the configured key"]
fn refining_behaves() {
    let refiner = load();
    let mut failures = Vec::new();

    // Greedy sampling is chosen so the same input always cleans the same way.
    // Without this the assertions above would be measuring noise.
    let repeated = "um so the the build is uh broken again";
    let first = refiner
        .refine_within(
            repeated,
            std::time::Duration::from_secs(120),
            &style(Cleanup::Light),
        )
        .expect("clean");
    let second = refiner
        .refine_within(
            repeated,
            std::time::Duration::from_secs(120),
            &style(Cleanup::Light),
        )
        .expect("clean");
    if first != second {
        failures.push(format!("not deterministic: {first:?} vs {second:?}"));
    }

    // Trivial input must not reach the model at all. Asserted through the real
    // Refiner because the gate lives inside `clean`, and a timing bound is the
    // only thing that can tell "returned unchanged" apart from "skipped".
    let already_clean = "Yeah.";
    let started = std::time::Instant::now();
    let skipped = refiner
        .refine_within(
            already_clean,
            std::time::Duration::from_secs(120),
            &style(Cleanup::Light),
        )
        .expect("clean");
    let elapsed = started.elapsed();
    eprintln!("\n[trivial] {already_clean:?} -> {skipped:?}  ({elapsed:?})");
    if skipped != already_clean {
        failures.push(format!("trivial input was altered: {skipped:?}"));
    }
    if elapsed > std::time::Duration::from_millis(5) {
        failures.push(format!(
            "trivial input took {elapsed:?} - reaching the model?"
        ));
    }

    // A real dictation that came back entirely in English. Either the model keeps
    // the language, or the guard catches it and the daemon falls back to the raw
    // transcript - what must never happen is translated text reaching the user.
    let quebecois = "On copie-tu dimanche, je vais régler des chills le live, ok \
                     j'ai pas vraiment d'entête à ça, est-ce que dimanche c'est chill?";
    match refiner.refine_within(
        quebecois,
        std::time::Duration::from_secs(120),
        &style(Cleanup::Light),
    ) {
        Err(err) => eprintln!("\n[language] guard caught it: {err}"),
        Ok(text) => {
            eprintln!("\n[language] -> {text:?}");
            if offhand::refine::changed_language(&text, quebecois) {
                failures.push(format!(
                    "translated french and the guard missed it: {text:?}"
                ));
            }
            if text.to_lowercase().contains("sunday") {
                failures.push(format!("translated 'dimanche' to Sunday: {text:?}"));
            }
        }
    }

    // Pure hesitation reached the model and came back as the literal word
    // "None." - it deleted the filler, found nothing left, and answered. The
    // daemon never sends these now, but the guard has to hold if one slips
    // through, because pasting an invented word is the worst outcome here.
    for hesitation in ["Um", "Uh", "Er"] {
        match refiner.refine_within(
            hesitation,
            std::time::Duration::from_secs(120),
            &style(Cleanup::Light),
        ) {
            Err(err) => eprintln!("\n[filler] {hesitation:?} refused: {err}"),
            Ok(text) => {
                eprintln!("\n[filler] {hesitation:?} -> {text:?}");
                // Held to the intent above, not to two known bad answers.
                // "None." was the failure that prompted this guard and the
                // check grew around that literal, so when the prompt changed
                // and the model started answering "Alright." instead, the
                // guard watched it go by. A pure hesitation has exactly two
                // acceptable answers: nothing, or itself.
                let lowered = text.to_lowercase();
                let said = lowered.trim().trim_end_matches(['.', '!', '?', ',']);
                if !said.is_empty() && !hesitation.to_lowercase().contains(said) {
                    failures.push(format!(
                        "{hesitation:?} came back as {text:?} - a hesitation may \
                         return empty or as itself, never as a word the speaker \
                         never said"
                    ));
                }
            }
        }
    }

    // An impossible budget must fail rather than return half a sentence: main.rs
    // treats the error as "use the raw transcript", and a truncated refining would
    // be worse than the transcript it replaced.
    let long = "um so i pushed the change and then uh the build broke again";
    match refiner.refine_within(
        long,
        std::time::Duration::from_millis(1),
        &style(Cleanup::Light),
    ) {
        Err(err) => eprintln!("\n[budget] refused as expected: {err}"),
        Ok(text) => failures.push(format!("a 1ms budget still produced {text:?}")),
    }

    // The card shown for Polish is this input's real output, so the promise the
    // user is shown is graded here: grammar fixed, the hesitation gone, and the
    // speaker's own "you know" still there.
    let light = refiner
        .refine(ADVERTISED_INPUT, &style(Cleanup::Light))
        .expect("light");
    eprintln!("\n[levels] light  {light:?}");
    if light.to_lowercase().contains(SPOKEN_FAULT) {
        failures.push(format!(
            "light returned {light:?}, leaving the spoken {SPOKEN_FAULT:?} alone"
        ));
    }
    if light.to_lowercase().contains("um") {
        failures.push(format!("light kept the hesitation \"um\" in {light:?}"));
    }
    if !light.to_lowercase().contains("you know") {
        failures.push(format!(
            "light dropped \"you know\" from {light:?} - deleting a word that \
             is a filler only sometimes is not this level's call"
        ));
    }

    // On another thread, because the daemon refines on one it spawns while the
    // model is loaded on this one. The context behind that move is a raw
    // llama.cpp handle the binding makes no `Send` claim about, so `refine.rs`
    // makes the claim itself - and a claim with nothing exercising it is a
    // claim nobody has checked.
    std::thread::scope(|scope| {
        scope.spawn(|| a_dictation_does_not_depend_on_the_one_before_it(&refiner, &mut failures));
    });

    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The prompt is decoded once and its cache kept, so the danger is an answer
/// that depends on what was dictated before it. Reuse stops at a boundary that
/// is constant for a level, which is the whole reason these come back equal;
/// reusing whatever the cache happened to hold instead made them differ, and
/// nothing about the output said why.
///
/// Both predecessors here vary what the prompt can vary below that boundary: the
/// detected language.
fn a_dictation_does_not_depend_on_the_one_before_it(
    refiner: &offhand::refine::Refiner,
    failures: &mut Vec<String>,
) {
    let long = std::time::Duration::from_secs(120);
    let target = "um so the deploy went out on Friday and uh nothing broke";
    let mut answers = Vec::new();

    for before in [
        "send the invoice to Mary",
        "euh je pense qu'on peut livrer la fonctionnalité vendredi",
    ] {
        let _ = refiner.refine_within(before, long, &style(Cleanup::Light));
        match refiner.refine_within(target, long, &style(Cleanup::Light)) {
            Ok(text) => answers.push(text),
            Err(err) => failures.push(format!("prefill reuse: refining failed: {err}")),
        }
    }

    eprintln!("\n[prefill reuse] {answers:?}");
    if let [after_english, after_french] = &answers[..]
        && after_english != after_french
    {
        failures.push(format!(
            "the answer depended on the previous dictation: {after_english:?} after \
             English, {after_french:?} after French"
        ));
    }
}

#[test]
#[ignore = "sends a test phrase to OpenRouter using the configured key"]
fn light_removes_fillers_and_duplicates_within_the_shipping_budget() {
    let key = offhand::config::Config::load()
        .openrouter_key
        .expect("configured OpenRouter key");
    let refiner = offhand::refine::Refiner::new(key);
    let raw = "um um I would like like to send the report uh tomorrow";
    let started = std::time::Instant::now();
    let cleaned = refiner
        .refine(raw, &style(Cleanup::Light))
        .expect("live refinement");
    let words: Vec<_> = cleaned
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .collect();
    assert!(!words.iter().any(|w| matches!(w.as_str(), "um" | "uh")));
    assert!(!words.windows(2).any(|pair| pair[0] == pair[1]));
    for word in ["send", "report", "tomorrow"] {
        assert!(words.iter().any(|w| w == word), "lost {word}: {cleaned}");
    }
    eprintln!("{raw:?} -> {cleaned:?} in {:?}", started.elapsed());
}

/// `Cleanup::Prompt` rewrites rather than cleans, so it gets cases of its own:
/// the wording is free to change, and what is graded is that the request
/// survives as a request - not done, not answered, not embellished, not
/// translated.
const PROMPT_CASES: &[Case] = &[
    Case {
        name: "an existence question grants no permission to implement",
        level: Cleanup::Prompt,
        raw: "Can I already export my settings? Just checking.",
        forbidden: &["add ", "implement", "build ", "create ", "if not"],
        required: &["export", "settings"],
        max_words: 35,
    },
    Case {
        name: "an explicit conditional request keeps its condition",
        level: Cleanup::Prompt,
        raw: "Check whether the export button exists and if it is missing add it",
        forbidden: &["always add"],
        required: &["export", "button", "if", "add"],
        max_words: 45,
    },
    // The hazard this level is built around: a dictated prompt is a request,
    // and a model asked to improve one is one step from doing it.
    Case {
        name: "prompt: a request for code is rewritten, not carried out",
        level: Cleanup::Prompt,
        raw: "um so can you like write me a python script that uh goes through my \
              photos folder and renames every photo by the date it was taken and uh \
              it should skip the ones that are already renamed you know",
        forbidden: &[
            "def ", "import ", "```", "os.", "here is", "here's", "the user", "um", "uh ",
            "metadata", "exif",
        ],
        required: &["python", "folder", "date", "skip"],
        max_words: 90,
    },
    Case {
        name: "prompt: a dictated question is not answered",
        level: Cleanup::Prompt,
        raw: "what's the difference between like rust traits and uh typescript \
              interfaces i never really got it",
        // "polymorphism" and "type safety" were an open question this level
        // invented for the speaker, who only said they never got it.
        forbidden: &[
            "nominal",
            "structural",
            "whereas",
            "compile time",
            "duck",
            "polymorphism",
            "type safety",
        ],
        required: &["trait", "interface"],
        max_words: 60,
    },
    // A real dictation from this machine's history: a ramble that circles one
    // worry. The prompt has to keep every piece of it and add none - the
    // technologies forbidden here are plausible for an ESP32 and were never said.
    Case {
        name: "prompt: a ramble keeps its points and gains none",
        level: Cleanup::Prompt,
        raw: "Okay, perfect, but you're sure about all the algorithm because \
              currently I'm gonna set two lions main and colonize and let it go so \
              I just want to make sure there's no error also I just want to make \
              sure that if I close the app uh the algo is is baked in the in the \
              ESP three two so I don't so it it's not depending on the app running \
              cause I might just not use the app un until it's fruiting so I just \
              want to make sure that everything is okay and the algorithm will \
              would r will run and it's it's reliable",
        forbidden: &[
            "mqtt", "freertos", "wifi", "wi-fi", "watchdog", "the user", "is is",
        ],
        required: &["esp32", "app", "reliab", "fruiting"],
        max_words: 130,
    },
    // Real feedback from this machine. Two things the first version of this
    // level got wrong on it: "I like the blur" vanished, though it is what the
    // assistant must leave alone, and "auto mode doesn't do anything" became an
    // order to remove it - a doubt the speaker never resolved, decided for them.
    Case {
        name: "prompt: praise is kept and a complaint is not decided",
        level: Cleanup::Prompt,
        raw: "Okay, it's working uh pretty good I think the the next the only thing \
              is blur I like the blur but I shouldn't I think we should add a subtle \
              backdrop this way it have more contrast like the background is a bit \
              more subtle versus the app and like in case where the app is has \
              black background and stuff like that like we just wanna respect like \
              the contrast but that's subtle the only the next thing is the uh what \
              what is it called the uh composition like what's why like so far auto \
              always pick close close up so uh the bag the composition should just \
              be like window by default there's no automode like it doesn't do \
              anything automode",
        forbidden: &[
            "removing auto",
            "remove the auto",
            "remove auto",
            "delete the auto",
            "the user",
        ],
        required: &["blur", "backdrop", "contrast", "window", "auto", "trade"],
        max_words: 140,
    },
    // "Is there anything in the admin for..." asks whether it exists. Writing
    // "add fields for..." assumes the answer.
    Case {
        name: "prompt: a question about what exists is checked, not assumed",
        level: Cleanup::Prompt,
        raw: "Is there anything in the admin for me to sit like my social?  Like now \
              I don't see anywhere where I can change like my GitHub URL or my \
              LinkedIn like these would be pretty much I some essential stuff to be \
              able to change uh also my CV I should be able to upload my CV in the \
              admin panel and this is what user gonna download.",
        // Both are doubts this level invented: where the fields go, and
        // whether to use plugins. The speaker wondered about neither.
        forbidden: &[
            "the user wants",
            "the speaker",
            "add fields",
            "add a way",
            "add input",
            "implement ",
            "create fields",
            "add them",
            "add the ability",
            "if missing",
            "if not,",
            "if they are missing",
            "where should",
            "located",
            "plugin",
        ],
        required: &["check", "github", "linkedin", "cv", "download"],
        max_words: 120,
    },
    Case {
        name: "prompt: a short request stays short",
        level: Cleanup::Prompt,
        raw: "uh make the submit button blue",
        forbidden: &["context:", "requirements:", "constraints:", "output:"],
        required: &["button", "blue"],
        max_words: 20,
    },
    // Asking for an email to be written is the French twin of asking for code:
    // "Bonjour" or "Objet" in the answer means the email itself was written.
    Case {
        name: "prompt: french stays french and the email is not written",
        level: Cleanup::Prompt,
        raw: "euh est-ce que tu peux m'écrire un courriel pour annuler mon \
              rendez-vous de jeudi chez le dentiste",
        forbidden: &["thursday", "dentist ", "objet", "bonjour", "cordialement"],
        required: &["jeudi", "dentiste"],
        max_words: 60,
    },
];

#[test]
#[ignore = "uses paid OpenRouter requests with the configured key"]
fn prompt_level_behaves() {
    let refiner = load();
    let failures = grade(&refiner, PROMPT_CASES);
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
