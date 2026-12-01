//! Languages: English (the source strings, in the code) and French (the
//! table below). The page sets the language before mounting anything
//! (`setLanguage`); changing it reloads the page, so nothing here is reactive.
//!
//! - `tr("English text")`: the text in the current language;
//! - `trf("{0} of {1}", &[a, b])`: the same, with numbered placeholders;
//! - `Text`: a catalogue string, either plain or `{ "en": …, "fr": … }`.
//!
//! A string missing from the table shows in English: add it here.

use std::cell::Cell;
use std::collections::HashMap;

use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Fr,
}

thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::En) };
}

/// "en" or "fr" (anything else: English).
#[wasm_bindgen(js_name = setLanguage)]
pub fn set_language(lang: &str) {
    LANG.with(|l| l.set(if lang.starts_with("fr") { Lang::Fr } else { Lang::En }));
}

pub fn lang() -> Lang {
    LANG.with(Cell::get)
}

pub fn tr(en: &'static str) -> &'static str {
    match lang() {
        Lang::En => en,
        Lang::Fr => fr(en).unwrap_or(en),
    }
}

/// A message from elsewhere (the server, the page): translated when it is known.
pub fn tr_msg(msg: &str) -> String {
    match lang() {
        Lang::En => msg.to_owned(),
        Lang::Fr => fr(msg).map(str::to_owned).unwrap_or_else(|| msg.to_owned()),
    }
}

pub fn trf(template: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    let mut s = tr(template).to_owned();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), &a.to_string());
    }
    s
}

/// A catalogue text: a plain string, or one per language.
#[derive(Clone, Deserialize, PartialEq, Default)]
#[serde(untagged)]
pub enum Text {
    #[default]
    None,
    Plain(String),
    Langs(HashMap<String, String>),
}

impl Text {
    pub fn get(&self) -> String {
        match self {
            Text::None => String::new(),
            Text::Plain(s) => s.clone(),
            Text::Langs(m) => {
                let key = if lang() == Lang::Fr { "fr" } else { "en" };
                m.get(key).or_else(|| m.get("en")).or_else(|| m.values().next()).cloned().unwrap_or_default()
            }
        }
    }
}

fn fr(en: &str) -> Option<&'static str> {
    Some(match en {
        // --- splash and boot menu ------------------------------------------------------
        "Your assistant, at home" => "Ton assistant, chez toi",
        "Starting…" => "Démarrage…",
        "Loading unkernel (Linux on WebAssembly)" => "Chargement d'unkernel (Linux en WebAssembly)",
        "Booting Linux" => "Démarrage de Linux",
        "Mounting the NixOS image" => "Montage de l'image NixOS",
        "systemd · NixOS" => "systemd · NixOS",
        "Starting services" => "Démarrage des services",
        "Network" => "Réseau",
        "Opening a session" => "Ouverture de la session",
        "Reading the saved session" => "Lecture de la session sauvegardée",
        "Resuming the machine" => "Reprise de la machine",
        "Reconnecting" => "Reconnexion",
        "Ready in {0}s" => "Prête en {0} s",
        "This is taking longer than expected. The boot log may tell why." => "C'est plus long que prévu. Le journal de démarrage dira peut-être pourquoi.",
        "Blur the log" => "Flouter le journal",
        "Show the log" => "Voir le journal",
        "Boot log" => "Journal de démarrage",
        "Unlock your key to resume, or choose a fresh boot." => "Déverrouille ta clé pour reprendre, ou choisis un démarrage à neuf.",
        "Resume my session" => "Reprendre ma session",
        "Fresh boot · {0}" => "Démarrage à neuf · {0}",
        "saved with another key: cannot resume" => "sauvegardée avec une autre clé : impossible de reprendre",
        "{0} · locked: your key" => "{0} · verrouillée : ta clé",
        "Resuming in {0}s" => "Reprise dans {0} s",
        "Booting in {0}s" => "Démarrage dans {0} s",
        "↑↓ to choose" => "↑↓ pour choisir",
        "Enter to boot" => "Entrée pour démarrer",
        "Configure" => "Régler",
        "any key" => "une touche",
        "Defaults" => "Par défaut",
        "Resume" => "Reprendre",
        "Boot" => "Démarrer",
        "Interface" => "Interface",
        "Machine" => "Machine",
        "Disk" => "Disque",
        "Key" => "Clé",
        "Language" => "Langue",
        "CPUs" => "Processeurs",
        "Memory" => "Mémoire",
        "Size" => "Taille",
        "1 CPU" => "1 processeur",
        "{0} CPUs" => "{0} processeurs",
        "{0} disk" => "disque {0}",
        "{0} disk, erased" => "disque {0}, effacé",
        "throwaway disk" => "disque jetable",
        "User" => "Utilisateur",
        "your spaces, modules and assistant" => "tes espaces, modules et assistant",
        "Code" => "Code",
        "terminals, files, editor (VS Code)" => "terminaux, fichiers, éditeur (VS Code)",
        "Keep my changes" => "Garder mes changements",
        "saved in this browser (OPFS)" => "gardés dans ce navigateur (OPFS)",
        "Throwaway" => "Jetable",
        "in memory, gone at reload" => "en mémoire, perdus au rechargement",
        " Erase my changes at this boot (start over from the image)" => " Effacer mes changements à ce démarrage (repartir de l'image)",
        " Remember for the next boots" => " Retenir pour les prochains démarrages",
        "Your key" => "Ta clé",
        "Unlock" => "Déverrouiller",
        "File…" => "Fichier…",
        "Passkey" => "Passkey",
        "Held by the server" => "Gardée par le serveur",
        "encrypted with its key; sessions on the server can use my secrets" => "chiffrée avec sa clé ; les sessions sur le serveur peuvent utiliser mes secrets",
        "Held by me" => "Détenue par moi",
        "only I can read my secrets; I give it on a new device" => "moi seul peux lire mes secrets ; je la redonne sur un nouvel appareil",
        "Your new key. Save it now: it is not shown again, and nobody can recover it." => "Ta nouvelle clé. Garde-la maintenant : elle ne sera plus affichée, et personne ne pourra la retrouver.",
        "Download" => "Télécharger",
        "I saved it" => "Je l'ai gardée",
        " Keep my key on this device (passkey)" => " Garder ma clé sur cet appareil (passkey)",
        "Boot entries" => "Entrées de démarrage",
        "Changes to the system" => "Changements du système",
        "Who holds my key" => "Qui détient ma clé",

        // --- the Bureau ----------------------------------------------------------------
        "failed" => "échec",
        "Home" => "Accueil",
        "Modules" => "Modules",
        "Account" => "Compte",
        "Spaces" => "Espaces",
        "Guest" => "Invité",
        "account" => "compte",
        "bound to this browser" => "lié à ce navigateur",
        "The \"code\" interface: terminals, files" => "L'interface « code » : terminaux, fichiers",
        "Code mode" => "Mode code",
        "Loading…" => "Chargement…",
        "Show / hide the assistant" => "Afficher / masquer l'assistant",
        "Create your account" => "Créer ton compte",
        "to find your session on another device" => "pour retrouver ta session sur un autre appareil",
        "Wake Baloo up" => "Réveiller Baloo",
        "enable the assistant and give its key" => "active l'assistant et donne sa clé",
        "Add a mailbox" => "Ajouter une boîte mail",
        "Baloo reads and sorts your mail" => "Baloo lit et trie ton courrier",
        "Connect GitHub" => "Connecter GitHub",
        "to publish your sites" => "pour publier tes sites",
        "Hello" => "Bonjour",
        "Hello, {0}" => "Bonjour, {0}",
        "Your NixOS system runs here, in the tab. Baloo is on the right if you need him." => "Ton système NixOS tourne ici, dans l'onglet. Baloo est à droite si tu as besoin de lui.",
        "{0} CPU · {1}" => "{0} CPU · {1}",
        "{0} GiB" => "{0} Gio",
        "{0} MiB" => "{0} Mio",
        "{0} GiB disk, kept" => "disque {0} Gio, gardé",
        " · session resumed" => " · session reprise",
        "disk kept" => "disque gardé",
        "throwaway session" => "session jetable",
        "None active" => "Aucun actif",
        "1 active" => "1 actif",
        "{0} active" => "{0} actifs",
        "choose what your machine does" => "choisis ce que ta machine fait",
        "all set" => "tout est prêt",
        "{0} to complete" => "{0} à compléter",
        "Secrets" => "Secrets",
        "{0} saved" => "{0} enregistré(s)",
        "key held by you" => "clé détenue par toi",
        "key kept by the server" => "clé gardée par le serveur",
        "Getting started" => "Pour bien démarrer",
        "Your spaces" => "Tes espaces",
        "Open" => "Ouvrir",
        "Enable" => "Activer",
        "Ready" => "Prêt",
        "To complete" => "À compléter",
        "Off" => "Désactivé",
        "Save" => "Enregistrer",
        "Saved" => "Enregistré",
        "{0}: saved in your vault" => "{0} : enregistré dans ton coffre",
        "saved" => "enregistré",
        "to provide" => "à fournir",
        "•••••••• (replace)" => "•••••••• (remplacer)",
        "Keep" => "Garder",
        "Enable the module" => "Activer le module",
        "Remove" => "Retirer",
        "Give a short name first: the secrets depend on it." => "Donne d'abord un nom court : les secrets en dépendent.",
        "Account created" => "Compte créé",
        "Signed in" => "Connecté",
        "GitHub is connected" => "GitHub est connecté",
        "Signed in as " => "Connecté en tant que ",
        "Your modules and your vault follow you on your other devices." => "Tes modules et ton coffre te suivent sur tes autres appareils.",
        "Sign out of this browser" => "Se déconnecter de ce navigateur",
        "You are a guest: everything is bound to this browser. Create an account to find it elsewhere, or sign in to yours." => "Tu es invité : tout est lié à ce navigateur. Crée un compte pour le retrouver ailleurs, ou connecte-toi à ton compte.",
        "Create an account" => "Créer un compte",
        "Sign in" => "Se connecter",
        "Username" => "Nom d'utilisateur",
        "Password" => "Mot de passe",
        "at least 10 characters" => "10 caractères au moins",
        "Create my account" => "Créer mon compte",
        "Sign me in" => "Me connecter",
        "Signing in reloads the page onto your machine (your disk and your session)." => "Te connecter recharge la page sur ta machine (ton disque et ta session).",
        "Your key is held by you" => "Ta clé est détenue par toi",
        "Your key is kept by the server" => "Ta clé est gardée par le serveur",
        "Nobody else can read your secrets. On a new device you will give it again (or use your passkey)." => "Personne d'autre ne peut lire tes secrets. Sur un nouvel appareil, il faudra la redonner (ou ta passkey).",
        "SSH key" => "Clé SSH",
        "Your machine uses it for git and SSH; the private key stays in this page, never in the machine. Add the public key at your host or on GitHub." => "Ta machine l'utilise pour git et SSH ; la clé privée reste dans cette page, jamais dans la machine. Ajoute la clé publique chez ton hébergeur ou sur GitHub.",
        "Copy" => "Copier",
        "Copied" => "Copiée",
        "Available once your vault is unlocked." => "Disponible quand ton coffre est déverrouillé.",
        "Connected" => "Connecté",
        "Failed" => "Échec",
        "a full path, like /home/user/.config/app/token (not in /nix, /proc, /sys, /dev)" => "un chemin complet, comme /home/user/.config/app/token (pas dans /nix, /proc, /sys, /dev)",
        "Welcome" => "Bienvenue",
        "Mowgli is your machine in this tab, with Baloo, an assistant who takes care of your mail, your accounting and your websites. A few questions and you are set." => "Mowgli, c'est ta machine dans cet onglet, avec Baloo, un assistant qui s'occupe de ton courrier, de ta compta et de tes sites. Quelques questions et c'est parti.",
        "Your language" => "Ta langue",
        "Skip, I will look around" => "Passer, je fais le tour moi-même",
        "Continue" => "Continuer",
        "What do you want to do?" => "Que veux-tu faire ?",
        "Pick what you need; you can add the rest later in Settings › Connections." => "Choisis ce dont tu as besoin ; le reste s'ajoute plus tard dans Réglages › Connexions.",
        "Back" => "Retour",
        "Nothing for now" => "Rien pour l'instant",
        "Connect {0}" => "Connecter {0}",
        "Fill in what you know; passwords go to your encrypted vault. \"Later\" is fine too." => "Remplis ce que tu sais ; les mots de passe vont dans ton coffre chiffré. « Plus tard », c'est bien aussi.",
        "Later" => "Plus tard",
        "Save and continue" => "Enregistrer et continuer",
        "Meet Baloo" => "Voici Baloo",
        "Baloo reads, sorts and prepares; he always asks before anything leaves your machine (sending a mail, publishing, paying). He needs a model to think with." => "Baloo lit, trie et prépare ; il demande toujours avant ce qui quitte ta machine (envoyer un mail, publier, payer). Il lui faut un modèle pour réfléchir.",
        "Finish" => "Terminer",
        "Details" => "Détails",
        "Services" => "Services",
        "your accounts elsewhere: mail, accounting…" => "tes comptes ailleurs : courrier, compta…",
        "Projects" => "Projets",
        "what you build with them: a website…" => "ce que tu construis avec : un site…",
        "Test the connection" => "Tester la connexion",
        "Testing…" => "Test en cours…",
        "Save first: the test uses the saved settings" => "Enregistre d'abord : le test utilise les réglages enregistrés",
        "email addresses, separated by commas" => "des adresses e-mail, séparées par des virgules",
        "a server name, and its port after a colon if needed" => "un nom de serveur, et son port après deux-points si besoin",
        "git on github.com uses your token, through the vault." => "git sur github.com utilise ton jeton, via le coffre.",
        "To clone and publish your sites. You confirm on github.com with a code; the token goes to your vault." => "Pour cloner et publier tes sites. Tu valides sur github.com avec un code ; le jeton va dans ton coffre.",
        "Type this code at" => "Tape ce code sur",
        "Waiting for GitHub…" => "En attente de GitHub…",
        "Unknown space." => "Espace inconnu.",
        "This space is coming soon" => "Cet espace arrive bientôt",
        "What it will do:" => "Ce qu'on y fera :",
        "Meanwhile, Baloo can already take care of it when you ask, for example:" => "En attendant, Baloo peut déjà s'en occuper à ta demande, par exemple :",
        "Your mailboxes at a glance, sorted by Baloo (urgent, invoices, to answer)" => "Tes boîtes en un coup d'œil, triées par Baloo (urgent, factures, à répondre)",
        "Read, reply: Baloo drafts, you send" => "Lire, répondre : Baloo prépare les brouillons, tu envoies",
        "An invoice received goes to the accounting in one click" => "Une facture reçue part dans la compta en un clic",
        "\"Baloo, what important came in since yesterday?\"" => "« Baloo, qu'est-ce qui est arrivé d'important depuis hier ? »",
        "Clients, time spent, what is left to invoice" => "Clients, temps passé, ce qui reste à facturer",
        "Invoices with the Swiss QR-bill: draft, validation, sending" => "Factures avec QR-facture suisse : brouillon, validation, envoi",
        "Payments and unpaid invoices" => "Paiements et impayés",
        "\"Baloo, what is left to invoice this month?\"" => "« Baloo, qu'est-ce qui reste à facturer ce mois ? »",
        "Your sites and their unpublished changes" => "Tes sites, leurs changements non publiés",
        "Edit and preview live" => "Modifier et prévisualiser en direct",
        "Publish to GitHub, over FTP or SSH, with a history to go back" => "Publier sur GitHub, en FTP ou en SSH, avec un historique pour revenir en arrière",
        "\"Baloo, change the opening hours on my site\"" => "« Baloo, change les horaires d'ouverture sur mon site »",
        "English" => "English",
        "Français" => "Français",
        "Baloo is awake" => "Baloo est réveillé",
        "Assistant" => "Assistant",
        "Admin" => "Admin",
        "Sign in or create an account" => "Se connecter ou créer un compte",
        "Show the empty guests ({0})" => "Afficher les invités vides ({0})",
        // --- the server's messages (tr_msg) ---
        "This account already has a name." => "Ce compte a déjà un nom.",
        "A username is 3 to 32 characters: a-z, 0-9, . _ -" => "Un nom d'utilisateur fait 3 à 32 caractères : a-z, 0-9, . _ -",
        "The password needs at least 10 characters." => "Le mot de passe doit faire au moins 10 caractères.",
        "This username is taken." => "Ce nom d'utilisateur est déjà pris.",
        "Wrong username or password." => "Nom d'utilisateur ou mot de passe incorrect.",
        "A secret name is a-z, 0-9, . _ - and /, 128 at most." => "Un nom de secret utilise a-z, 0-9, . _ - et /, 128 au plus.",
        "admins only" => "réservé aux admins",
        "This username is reserved." => "Ce nom d'utilisateur est réservé.",
        "nixontab is open in another tab, which keeps the changes: this one is a throwaway copy" => "nixontab est ouvert dans un autre onglet, qui garde les changements : celui-ci est une copie jetable, rien n'y sera gardé.",
        "this browser gives no persistent storage here (a private window?): throwaway only" => "ce navigateur ne donne pas de stockage durable ici (fenêtre privée ?) : rien ne sera gardé.",
        "not an email address" => "ce n'est pas une adresse e-mail",
        "an address starting with https://" => "une adresse qui commence par https://",
        "lowercase letters, digits and -" => "lettres minuscules, chiffres et -",
        "Expand the assistant" => "Agrandir l'assistant",
        "Back to the side panel" => "Revenir au panneau latéral",
        "Welcome back" => "Bon retour",
        "Who are you?" => "Qui êtes-vous ?",
        "Continue as {0}" => "Continuer en tant que {0}",
        "Another account" => "Un autre compte",
        "Create the account" => "Créer le compte",
        "Continue as a guest" => "Continuer en invité",
        "Your machine is ready" => "Votre machine est prête",
        "Admin {0} acting as {1}" => "L'admin {0} agit en tant que {1}",
        "a guest" => "un invité",
        "Return to my account" => "Revenir à mon compte",
        "Every user of this server. Configure opens their machine in this tab, as them, for one hour; it is written in their access log. Secrets held by the user stay unreadable." => "Tous les utilisateurs de ce serveur. Configurer ouvre leur machine dans cet onglet, en leur nom, pour une heure ; c'est inscrit dans leur journal d'accès. Les secrets détenus par l'utilisateur restent illisibles.",
        "held by the user" => "détenue par l'utilisateur",
        "kept by the server" => "gardée par le serveur",
        "To do" => "À faire",
        "Planned: warn the user when an admin acts as them, or ask for their consent first (an access request)." => "Prévu : prévenir l'utilisateur quand un admin agit en son nom, ou demander d'abord son accord (une demande d'accès).",
        "Personality" => "Personnalité",
        "Directives" => "Directives",
        "Organisation" => "Organisation",
        "Set by your organisation; they come first and cannot be changed here. (No organisation yet.)" => "Fixées par ton organisation ; elles passent en premier et ne se changent pas ici. (Pas encore d'organisation.)",
        "Yours" => "Les tiennes",
        "Kept with your account, on every device and session." => "Gardées avec ton compte, sur tous tes appareils et sessions.",
        "This session" => "Cette session",
        "For this session only; they win over the others." => "Pour cette session seulement ; elles l'emportent sur les autres.",
        "e.g. Always answer in French" => "p. ex. Réponds toujours en français",
        "Add" => "Ajouter",
        "Who your assistant is, and the rules it follows. Everything here is also in ~/.session-config/, readable in the code interface." => "Qui est ton assistant, et les règles qu'il suit. Tout est aussi dans ~/.session-config/, lisible dans l'interface code.",
        "Whatever the personality, the house rules stay: it asks before sending, publishing, paying or deleting." => "Quelle que soit la personnalité, les règles de la maison restent : il demande avant d'envoyer, publier, payer ou supprimer.",
        "Changing it reloads the page (your session resumes)." => "La changer recharge la page (ta session reprend).",

        // --- Réglages (one page, four sections) ---------------------------------------
        "Add a connection to see its spaces." => "Ajoute une connexion pour voir ses espaces.",
        "Settings" => "Réglages",
        "Connections" => "Connexions",
        "Me" => "Moi",
        "account, language, security" => "compte, langue, sécurité",
        "size, what is kept" => "taille, ce qui est gardé",
        "personality, rules, model" => "personnalité, règles, modèle",
        "mail, git, accounting…" => "courrier, git, compta…",
        "Everything about you, your machine and Baloo, in one place." => "Tout ce qui te concerne, ta machine et Baloo, au même endroit.",
        "Done" => "C'est fait",
        "Security" => "Sécurité",
        "Your secrets are encrypted with your key, kept by the server. You can hold it yourself: then nobody else can read them, but you will give it on each new device." => "Tes secrets sont chiffrés avec ta clé, gardée par le serveur. Tu peux la garder toi-même : personne d'autre ne pourra alors les lire, mais il faudra la donner sur chaque nouvel appareil.",
        "Your key is not here: give it to read your secrets." => "Ta clé n'est pas là : donne-la pour lire tes secrets.",
        "Move to a new key that only you will hold? Your secrets are encrypted again to it, and the server forgets the old one. Without this key, nobody can read them, you included." => "Passer à une nouvelle clé que toi seul garderas ? Tes secrets sont chiffrés à nouveau avec elle, et le serveur oublie l'ancienne. Sans cette clé, personne ne peut les lire, toi compris.",
        "Make my key" => "Créer ma clé",
        "Cancel" => "Annuler",
        "Hold my key myself" => "Garder ma clé moi-même",
        "Give my key back to the server" => "Confier ma clé au serveur",
        "Remember it on this device (passkey)" => "Se souvenir sur cet appareil (passkey)",
        "The machine's settings are not available here." => "Les réglages de la machine ne sont pas disponibles ici.",
        "Saved for the next start" => "Enregistré pour le prochain démarrage",
        "How big your machine is and what it keeps. These settings are read when the machine starts: they apply at the next start, or now if you restart it." => "La taille de ta machine et ce qu'elle garde. Ces réglages sont lus au démarrage de la machine : ils s'appliquent au prochain démarrage, ou tout de suite si tu la redémarres.",
        "Hide the details" => "Masquer le détail",
        "Advanced: CPUs, memory and disk in detail" => "Avancé : CPU, mémoire et disque au détail",
        "What is kept" => "Ce qui est gardé",
        "Files, settings and programs you add stay from one session to the next." => "Fichiers, réglages et programmes ajoutés restent d'une session à l'autre.",
        "Throwaway session" => "Session jetable",
        "Starts from scratch every time; nothing is kept." => "Repart de zéro à chaque fois ; rien n'est gardé.",
        "Erase my changes…" => "Effacer mes changements…",
        "Everything you changed in the machine (files, programs, settings) is erased at the next start: it starts again as new. Your account, your secrets and your connections stay." => "Tout ce que tu as changé dans la machine (fichiers, programmes, réglages) est effacé au prochain démarrage : elle repart comme neuve. Ton compte, tes secrets et tes connexions restent.",
        "Erase at the next start" => "Effacer au prochain démarrage",
        "Your changes will be erased at the next start." => "Tes changements seront effacés au prochain démarrage.",
        "At startup" => "Au démarrage",
        "Open the Wizard" => "Ouvrir le Wizard",
        "your spaces, your settings and Baloo" => "tes espaces, tes réglages et Baloo",
        "Open the code mode" => "Ouvrir le mode code",
        "Not applied yet." => "Pas encore appliqué.",
        "Saved for the next start." => "Enregistré pour le prochain démarrage.",
        "Size and what is kept apply when the machine starts. Restarting keeps your files; the programs running in the machine start again." => "La taille et ce qui est gardé s'appliquent au démarrage de la machine. Redémarrer garde tes fichiers ; les programmes lancés dans la machine repartent.",
        "Keep for the next start" => "Garder pour le prochain démarrage",
        "Restarting…" => "Redémarrage…",
        "Restart to apply" => "Redémarrer pour appliquer",
        "What your machine uses to talk to the world: your mail, your accounting, your sites, GitHub. Settings are kept with your account; passwords and keys go to your encrypted vault, never into the settings." => "Ce que ta machine utilise pour parler au monde : ton courrier, ta compta, tes sites, GitHub. Les réglages sont gardés avec ton compte ; mots de passe et clés vont dans ton coffre chiffré, jamais dans les réglages.",
        "Model" => "Modèle",
        "Which model Baloo thinks with, and its key (kept in your vault)." => "Le modèle avec lequel Baloo réfléchit, et sa clé (gardée dans ton coffre).",
        "Connection settings" => "Réglages de la connexion",
        "Small" => "Petite",
        "Normal" => "Normale",
        "Large" => "Grande",
        "small" => "petite",
        "normal" => "normale",
        "large" => "grande",
        "custom size" => "sur mesure",

        // --- the startup screen: the machine in one line -------------------------------
        "kept" => "gardée",
        "throwaway" => "jetable",
        "Machine:" => "Machine :",
        "CPUs, memory, disk, what is kept, your key" => "CPU, mémoire, disque, ce qui est gardé, ta clé",
        "Change" => "Changer",
        "Something wrong?" => "Un souci ?",
        "Boot the machine instead of resuming the saved session; your files stay" => "Démarre la machine au lieu de reprendre la session sauvegardée ; tes fichiers restent",
        "Fresh start" => "Redémarrer à neuf",

        // --- the agent view ------------------------------------------------------------
        "unknown error" => "erreur inconnue",
        "Connect a model. Credentials stay in the agent worker's memory for this tab only: not stored, not sent to the VM." => "Connecte un modèle. Les identifiants restent dans la mémoire du worker de l'agent pour cet onglet : ni stockés, ni envoyés à la VM.",
        "Provider" => "Fournisseur",
        "Anthropic · API key" => "Anthropic · clé API",
        "Anthropic · OAuth access token" => "Anthropic · jeton d'accès OAuth",
        "OpenAI-compatible endpoint" => "Point d'accès compatible OpenAI",
        "Base URL" => "URL de base",
        "API key" => "Clé API",
        "Access token" => "Jeton d'accès",
        "API key (optional for local servers)" => "Clé API (facultative pour les serveurs locaux)",
        "Model (required)" => "Modèle (requis)",
        "Model (default: claude-opus-5-5)" => "Modèle (par défaut : claude-opus-5-5)",
        "Go through the nixontab relay" => "Passer par le relais nixontab",
        "Calls go straight from your browser, which needs the endpoint to allow CORS (OpenAI and OpenRouter do). For one that does not, use the relay: requests pass through this site's server, which does not store the key." => "Les appels partent directement de ton navigateur, ce qui demande que le point d'accès autorise CORS (OpenAI et OpenRouter le font). Sinon, utilise le relais : les requêtes passent par le serveur de ce site, qui ne garde pas la clé.",
        "Start" => "Démarrer",
        "Ask the agent to do something in the VM. It runs commands and edits files as your user; watch it work in the terminal." => "Demande à l'assistant de faire quelque chose dans la machine. Il lance des commandes et modifie des fichiers avec ton utilisateur ; regarde-le travailler dans le terminal.",
        "working…" => "au travail…",
        "Ask… (Enter to send, Shift+Enter for a newline)" => "Demande… (Entrée pour envoyer, Maj+Entrée pour une nouvelle ligne)",
        "Send" => "Envoyer",
        "Forget the conversation" => "Oublier la conversation",
        "Reset" => "Effacer",
        _ => return None,
    })
}
