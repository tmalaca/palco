//! The songs and sets a new library starts with.

use crate::i18n::tr;
use crate::library::{unix_now, Library, SongSet};

impl Library {
    pub fn seeded() -> Library {
        // the examples are no reason to replace a backup from an earlier installation
        let mut lib = Library { last_backup: unix_now(), ..Default::default() };
        let a = lib.add_song(tr(SEED_WELCOME).to_string());
        let b = lib.add_song(SEED_AMAZING.to_string());
        let c = lib.add_song(SEED_WELL.to_string());
        let d = lib.add_song(SEED_PRACTICE.to_string());
        let e = lib.add_song(SEED_SUNRISE.to_string());
        lib.song_mut(b).unwrap().favorite = true;
        lib.song_mut(b).unwrap().notes = tr("Começar só com voz no 1.º verso.").into();
        // examples of tags (Keywords line) and stars
        for (id, tags, stars) in [(b, tr("Hino, Lento"), 5u8), (c, tr("Hino"), 4), (e, tr("Animada"), 3)] {
            if let Some(s) = lib.song_mut(id) {
                if let Some(p) = s.text.find("\nKey:") {
                    s.text.insert_str(p, &format!("\nKeywords: {tags}"));
                }
                s.rating = stars;
            }
        }
        lib.sets.push(SongSet { name: tr("Ensaio de domingo").into(), songs: vec![b, e, c], folder: false, parent: None, date: "2027-01-10".into(), notes: tr("Chegar às 9h para o som.").into(), ..Default::default() });
        lib.sets.push(SongSet { name: tr("Exemplos").into(), songs: vec![a, d], folder: false, parent: None, ..Default::default() });
        lib.sets.push(SongSet { name: tr("Banda Exemplo").into(), songs: vec![c, e, a], folder: true, parent: None, ..Default::default() });
        lib.sets.push(SongSet { name: tr("Banda Exemplo — Festa").into(), songs: vec![e, c], folder: false, parent: Some(tr("Banda Exemplo").into()), ..Default::default() });
        lib.last_song = Some(b);
        // the same examples on every device, so that deleting them on one is enough
        for uid in lib.songs.iter_mut().map(|s| &mut s.uid).chain(lib.sets.iter_mut().map(|s| &mut s.uid)) {
            uid.clear();
        }
        crate::sync::ensure_identities(&mut lib);
        // and as if already seen in the cloud: until edited, they give way to what is there
        let examples = crate::sync::versions(&lib);
        crate::sync::mark_synced(&mut lib, &examples);
        lib
    }
}

const SEED_WELCOME: &str = "Bem-vindo ao Palco
Equipa Palco
Key: D
Tempo: 110
Time: 4/4
Duration: 2:30

Intro:
[D]  [A]  [Bm]  [G]

Verso 1:
[D]Toque em \"Músicas\" para ver a [A]biblioteca
[Bm]crie alinhamentos e organize o [G]ensaio
[D]o botão das definições está à [A]direita
[G]e o dos estilos muda o aspeto da [D]página

Refrão:
*[G]Linhas com asterisco ficam a [D]negrito
/[G]com barra ficam em [A]itálico
&red:[Bm]linhas com &red: ficam a [G]vermelho
>yellow:[G]ou com fundo [A]amarelo
(Repetir 2x)

Final:
[D] [A] [D]
";

const SEED_AMAZING: &str = "Amazing Grace
John Newton
Key: G
Tempo: 68
Time: 3/4

Verse 1:
A[G]mazing grace, how [G7]sweet the [C]sound
that [G]saved a wretch like [D]me
I [G]once was lost, but [G7]now am [C]found
was [G]blind, but [D]now I [G]see

Verse 2:
'Twas [G]grace that taught my [G7]heart to [C]fear
and [G]grace my fears re[D]lieved
How [G]precious did that [G7]grace ap[C]pear
the [G]hour I [D]first be[G]lieved

Verse 3:
Through [G]many dangers, [G7]toils and [C]snares
I [G]have already [D]come
'Tis [G]grace hath brought me [G7]safe thus [C]far
and [G]grace will [D]lead me [G]home
";

const SEED_WELL: &str = "It Is Well With My Soul
Horatio Spafford / Philip Bliss
Key: C
Tempo: 76
Time: 4/4

Verse 1:
When [C]peace like a [F]river at[C]tendeth my [G]way
When [C]sorrows like [Dm]sea billows [G]roll
What[C]ever my [C7]lot, Thou hast [F]taught me to [Dm]say
It is [C]well, [G]it is [C]well with my [F]soul[C]

Chorus:
It is [F]well [C]with my soul
It is [G]well, it is [C]well with my [F]soul[C]
";

const SEED_PRACTICE: &str = "Canção de Ensaio
Exemplo
Key: Em
Tempo: 92
Time: 6/8
Capo: 2

Verso:
[Em]Primeira linha de [C]exemplo
[G]para treinar a [D]mudança
[Em]com acordes [C]menores e [D/F#]baixos
[Em]trocados no [B7]fim

Ponte:
[Am7]Mais um pouco de [C]cor
[D]antes de vol[Em]tar
";

const SEED_SUNRISE: &str = "Nascer do Dia
Exemplo
Key: A
Tempo: 128
Time: 4/4
Flow: V1 PR R P R

Verso 1:
[A]Abre a janela e [E]deixa entrar
[F#m]a luz que chega [D]devagar

Pré-refrão:
[Bm]Tudo começa [D]outra vez
[E]agora

Refrão:
[A]Canta comigo [E]alto
[F#m]que o dia já [D]nasceu
[A]canta comigo [E]alto
[D]o céu é teu e [E]meu

Ponte:
[D]Oh [E]oh [F#m]oh
[D]Oh [E]oh [A]oh
";
