// The demo's songs: six from the film Cosmic Princess Kaguya! (2026), as the README's pictures
// show them. They belong to their owners; featherplay isn't connected with them, and the site
// says so wherever they show. No sound: the songs aren't ours to share, so the demo plays them
// silently (the clock, the bar and the lyrics move). The covers are the releases' own artwork,
// from Apple's public iTunes Search API, shrunk to 480 px AVIF; titles, artists and lengths
// from the same source. The six songs are on three releases (the film's fourth, its score,
// holds none of them), so there are three covers. The first song (where every player starts)
// is ray, its cover's lantern red sitting best by the brand red; the order after it keeps
// neighbours on different covers. Four songs carry a short excerpt of their synced lyrics from
// LRCLIB's public API, with a Hepburn romanization under each line, typed for the site (the
// app's own romanization may differ in detail).

export type LyricLine = {
  atMs: number;
  line: string;
  /** The line's romanization, shown under it (the app's romanization option). */
  ro?: string;
};

export type Song = {
  id: string;
  title: string;
  artist: string;
  /**
   * The release it's from, as Now playing's third line shows it ("album · year"). None for a
   * track that isn't on one: the app leaves the line out for a track without an album.
   */
  album?: { title: string; year: string };
  /** Under public/, 480 px AVIF, the release's artwork. */
  cover: string;
  /**
   * The cover's colour, as the app picks it (follow/colour.rs `dominant`): the glow and the
   * lyrics panel. Songs with one cover share it. AA-checked in tests/unit/data.test.ts.
   */
  colour: string;
  /** The song's length. */
  durationMs: number;
  /** Synced lines; empty shows the app's calm no-lyrics layout. */
  lyrics: LyricLine[];
};

/** The film every song is from, as the credit beside the players names it. */
export const film = "Cosmic Princess Kaguya!";
/** Where the lyrics come from, as the app's credit under the lines says it. */
export const lyricsProvider = "LRCLIB";

const lines = (rows: [number, string, string][]): LyricLine[] => rows.map(([atMs, line, ro]) => ({ atMs, line, ro }));

const remix = { title: "CPK! Remix", year: "2026" };
const kaguya = { title: "Cosmic Princess Kaguya!", year: "2026" };

export const songs: Song[] = [
  {
    id: "ray",
    title: "ray (CPK! Version)",
    artist: "Kaguya, Yachiyo Runami",
    album: kaguya,
    cover: "/covers/cosmic-princess-kaguya.avif",
    colour: "#AE6D6A",
    durationMs: 301_617,
    lyrics: lines([
      [57_870, "寂しくなんかなかったよ", "Sabishiku nanka nakatta yo"],
      [61_310, "ちゃんと寂しくなれたから yeah", "Chanto sabishiku nareta kara yeah"],
      [65_680, "いつまでどこまでなんて", "Itsu made doko made nante"],
      [68_950, "正常か異常かなんて", "Seijō ka ijō ka nante"],
      [72_710, "考える暇も無い程", "Kangaeru hima mo nai hodo"],
      [76_330, "歩くのは大変だ", "Aruku no wa taihen da"],
      [79_910, "楽しい方がずっといいよ", "Tanoshii hō ga zutto ii yo"],
      [83_670, "ごまかして笑っていくよ", "Gomakashite waratte iku yo"],
      [87_290, "大丈夫だ あの痛みは", "Daijōbu da, ano itami wa"],
      [90_790, "忘れたって消えやしない", "Wasureta tte kie ya shinai"],
      [94_990, "理想で作った道を", "Risō de tsukutta michi o"],
      [98_320, "現実が塗り替えていくよ", "Genjitsu ga nurikaete iku yo"],
    ]),
  },
  {
    id: "ex-otogibanashi",
    title: "Ex-Otogibanashi",
    artist: "ryo (supercell), Kaguya, Yachiyo Runami",
    album: { title: "Ex-Otogibanashi", year: "2026" },
    cover: "/covers/ex-otogibanashi.avif",
    colour: "#BB7388",
    durationMs: 217_000,
    lyrics: lines([
      [8_140, "今は昔 誰もが知る物語", "Ima wa mukashi, dare mo ga shiru monogatari"],
      [13_160, "かの有名なかぐや姫はこう言った", "Kano yūmei na Kaguya-hime wa kō itta"],
      [18_120, "そんな結末ちっとも望んでないし", "Sonna ketsumatsu chitto mo nozonde nai shi"],
      [23_220, "運命だからってキミそれで頷くの？", "Unmei da kara tte kimi sore de unazuku no?"],
      [28_330, "誰かの書いたお話じゃない", "Dareka no kaita ohanashi ja nai"],
      [33_410, "ここにいるキミと私", "Koko ni iru kimi to watashi"],
      [38_470, "懐かしいような 初めてのような", "Natsukashii yō na, hajimete no yō na"],
      [43_320, "そんな歌だ これは", "Sonna uta da, kore wa"],
      [48_530, "キミと今見てるこの景色 何億回思い出したろう", "Kimi to ima miteru kono keshiki, nan'okkai omoidashitarō"],
      [54_330, "七色きらめいて Ex-Otogibanashi", "Nanairo kirameite Ex-Otogibanashi"],
      [59_380, "そうよ 私がヒロイン そのハートを射抜いてあげる", "Sō yo, watashi ga hiroin, sono hāto o inuite ageru"],
      [64_450, "知らないなんて言わせない 名前呼んで 私は誰？", "Shiranai nante iwasenai, namae yonde, watashi wa dare?"],
      [69_190, "押しも押されぬお姫様", "Oshi mo osarenu ohimesama"],
    ]),
  },
  {
    id: "world-is-mine",
    title: "World is Mine (CPK! Remix)",
    artist: "ryo (supercell), Hatsune Miku",
    album: remix,
    cover: "/covers/cpk-remix.avif",
    colour: "#39A2AD",
    durationMs: 226_000,
    lyrics: lines([
      [690, "世界で一番おひめさま", "Sekai de ichiban ohimesama"],
      [4_490, "そういう扱い 心得てよね", "Sō iu atsukai kokoroete yo ne"],
      [29_090, "その一、いつもと違う髪形に気が付くこと", "Sono ichi, itsumo to chigau kamigata ni ki ga tsuku koto"],
      [33_820, "その二、ちゃんと靴まで見ること いいね？", "Sono ni, chanto kutsu made miru koto, ii ne?"],
      [37_530, "その三、わたしの一言には三つの言葉で返事すること", "Sono san, watashi no hitokoto ni wa mittsu no kotoba de henji suru koto"],
      [42_180, "わかったら 右手がお留守なのをなんとかして！", "Wakattara migite ga orusu na no o nantoka shite!"],
      [46_450, "別に わがままなんて言ってないんだから", "Betsu ni wagamama nante itte nai n da kara"],
      [50_540, "キミに心から思って欲しいの かわいいって", "Kimi ni kokoro kara omotte hoshii no, kawaii tte"],
      [61_600, "世界で一番おひめさま", "Sekai de ichiban ohimesama"],
      [65_590, "気が付いて ねえねえ 待たせるなんて論外よ", "Ki ga tsuite, nē nē, mataseru nante rongai yo"],
      [69_930, "わたしを誰だと思ってるの？", "Watashi o dare da to omotteru no?"],
      [73_780, "もう何だか あまいものが食べたい！", "Mō nandaka amai mono ga tabetai!"],
      [81_650, "いますぐによ", "Ima sugu ni yo"],
    ]),
  },
  {
    id: "reply",
    title: "Reply",
    artist: "KZ, Kaguya",
    album: kaguya,
    cover: "/covers/cosmic-princess-kaguya.avif",
    colour: "#AE6D6A",
    durationMs: 269_343,
    lyrics: [],
  },
  {
    id: "melt",
    title: "Melt (CPK! Remix)",
    artist: "ryo (supercell), Hatsune Miku",
    album: remix,
    cover: "/covers/cpk-remix.avif",
    colour: "#39A2AD",
    durationMs: 270_500,
    lyrics: lines([
      [24_300, "朝 目が覚めて", "Asa me ga samete"],
      [26_860, "真っ先に思い浮かぶ 君のこと", "Massaki ni omoiukabu kimi no koto"],
      [35_580, "思い切って 前髪を切った", "Omoikitte maegami o kitta"],
      [40_210, "「どうしたの？」って 聞かれたくて", "“Dō shita no?” tte kikaretakute"],
      [46_380, "ピンクのスカート お花の髪飾り", "Pinku no sukāto, ohana no kamikazari"],
      [52_050, "さして 出かけるの", "Sashite dekakeru no"],
      [54_910, "今日の私は かわいいのよ！", "Kyō no watashi wa kawaii no yo!"],
      [60_230, "メルト 溶けてしまいそう", "Meruto, tokete shimaisō"],
      [65_220, "好きだなんて 絶対に言えない…", "Suki da nante zettai ni ienai…"],
      [71_070, "だけど メルト 目も合わせられない", "Dakedo meruto, me mo awaserarenai"],
      [76_790, "恋に恋なんてしないわ わたし", "Koi ni koi nante shinai wa watashi"],
      [82_890, "だって 君のことが… 好きなの", "Datte kimi no koto ga… suki na no"],
    ]),
  },
  {
    id: "hoshifuru-umi",
    title: "Hoshifuru Umi",
    artist: "Aqu3ra, Yachiyo Runami",
    album: kaguya,
    cover: "/covers/cosmic-princess-kaguya.avif",
    colour: "#AE6D6A",
    durationMs: 253_441,
    lyrics: [],
  },
];

/** Where every player on the page starts: paused in the first song's chorus, on the lyrics. */
export const demoStart = { songId: songs[0].id, positionMs: 81_000 };

/** The line wherever the songs show: whose they are. */
export const ownership = "Songs and covers belong to their owners; featherplay isn’t connected with them.";

export const songById = (id: string) => songs.find((s) => s.id === id) ?? null;

/** Each cover once, by the first song with it: where covers stand side by side (the first
 *  screen's shelf, Make it yours' covers) no cover shows twice. */
export const releases = songs.filter((s, i) => songs.findIndex((o) => o.cover === s.cover) === i);

/**
 * The songs in an order where no two neighbours share a cover (for rows of cards), as near the
 * given order as that allows: each place takes the first song left whose cover differs from
 * the one before and still leaves the rest a way to be spaced. Where none does, the order stays.
 */
export function spaced(list: Song[]): Song[] {
  const left = [...list];
  const out: Song[] = [];
  const fits = (rest: Song[], first: string) => {
    const n = rest.length;
    return rest.every((s) => {
      const k = rest.filter((o) => o.cover === s.cover).length;
      return k <= (s.cover === first ? Math.floor(n / 2) : Math.floor((n + 1) / 2));
    });
  };
  while (left.length) {
    const prev = out.at(-1)?.cover;
    const i = left.findIndex((s, j) => s.cover !== prev && fits(left.filter((_, k) => k !== j), s.cover));
    out.push(...left.splice(i < 0 ? 0 : i, 1));
  }
  return out;
}
