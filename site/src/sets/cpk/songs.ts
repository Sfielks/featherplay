// The "cpk" song set: three songs from the film Cosmic Princess Kaguya! (2026) and three around
// it, each on a cover of its own. They belong to their owners; featherplay isn't connected with
// them, and the site says so wherever they show. No sound: the songs aren't ours to share, so
// the demo plays them silently (the clock, the bar and the lyrics move). The covers are the
// releases' own artwork, from Apple's public iTunes Search API (JP store), shrunk to 480 px
// AVIF; titles, artists and lengths from the same source. Each colour is the cover's, by the
// app's rule (follow/colour.rs `dominant`). Each song carries a short excerpt of its synced
// lyrics from LRCLIB's public API, with a Hepburn romanization under each line, typed for the
// site (the app's own romanization may differ in detail).
// The first song (where every player starts) is ray (CPK! Version); the original ray comes
// next ("then" beside the film's "now"); the order keeps light and dark covers apart, in the
// shelf's two rows of three (red, white, purple; pastel, night sky, dark) and in one row of six,
// where light and dark take turns.
import type { LyricLine, Rich, SongSet } from "../../data/song-types";

const lines = (rows: [number, string, string][]): LyricLine[] => rows.map(([atMs, line, ro]) => ({ atMs, line, ro }));

const film = "Cosmic Princess Kaguya!";
const fromFilm: Rich[] = [["from ", { text: film, work: true }], ["belongs to its owners"]];
const owners: Rich[] = [["belongs to its owners"]];
const ja = { lyricsLang: "ja", lyricsBy: "LRCLIB" };

export const set: SongSet = {
  songs: [
    {
      id: "ray",
      title: "ray (CPK! Version)",
      artist: "Kaguya, Yachiyo Runami",
      album: { title: "Cosmic Princess Kaguya!", year: "2026" },
      cover: "/covers/cosmic-princess-kaguya.avif",
      colour: "#AE6D6A",
      durationMs: 301_617,
      ...ja,
      credit: fromFilm,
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
      // The original of the film's ray (LRCLIB 2521760, 301 s): its own timings, its own line breaks.
      id: "ray-bump-of-chicken",
      title: "ray",
      artist: "BUMP OF CHICKEN",
      album: { title: "RAY", year: "2014" },
      cover: "/covers/ray-bump-of-chicken.avif",
      colour: "#6573A3",
      durationMs: 300_680,
      ...ja,
      credit: owners,
      lyrics: lines([
        [58_080, "寂しくなんかなかったよ", "Sabishiku nanka nakatta yo"],
        [61_450, "ちゃんと寂しくなれたから", "Chanto sabishiku nareta kara"],
        [65_430, "いつまでどこまでなんて", "Itsu made doko made nante"],
        [69_040, "正常か異常かなんて", "Seijō ka ijō ka nante"],
        [72_890, "考える暇も無い程 歩くのは大変だ", "Kangaeru hima mo nai hodo, aruku no wa taihen da"],
        [80_150, "楽しい方がずっといいよ", "Tanoshii hō ga zutto ii yo"],
        [83_850, "ごまかして笑っていくよ", "Gomakashite waratte iku yo"],
        [87_170, "大丈夫だ", "Daijōbu da"],
        [88_720, "あの痛みは 忘れたって消えやしない", "Ano itami wa, wasureta tte kie ya shinai"],
        [95_010, "理想で作った道を", "Risō de tsukutta michi o"],
        [98_110, "現実が塗り替えていくよ", "Genjitsu ga nurikaete iku yo"],
        [101_640, "思い出はその軌跡の上で", "Omoide wa sono kiseki no ue de"],
        [105_260, "輝きになって残っている", "Kagayaki ni natte nokotte iru"],
      ]),
    },
    {
      // LRCLIB 12150225 (305 s), the lines' text as the Melt the site showed before.
      id: "melt-10th-anniversary-mix",
      title: "メルト 10th ANNIVERSARY MIX",
      artist: "ryo (supercell) × やなぎなぎ",
      album: { title: "メルト 10th ANNIVERSARY MIX", year: "2017", single: true },
      cover: "/covers/melt-10th-anniversary-mix.avif",
      colour: "#5E4C8A",
      durationMs: 305_410,
      ...ja,
      credit: owners,
      lyrics: lines([
        [56_320, "朝 目が覚めて", "Asa me ga samete"],
        [58_430, "真っ先に思い浮かぶ 君のこと", "Massaki ni omoiukabu kimi no koto"],
        [67_590, "思い切って 前髪を切った", "Omoikitte maegami o kitta"],
        [71_880, "「どうしたの？」って 聞かれたくて", "“Dō shita no?” tte kikaretakute"],
        [78_070, "ピンクのスカート お花の髪飾り", "Pinku no sukāto, ohana no kamikazari"],
        [83_650, "さして 出かけるの", "Sashite dekakeru no"],
        [86_600, "今日の私は かわいいのよ！", "Kyō no watashi wa kawaii no yo!"],
        [92_530, "メルト 溶けてしまいそう", "Meruto, tokete shimaisō"],
        [97_040, "好きだなんて 絶対に言えない…", "Suki da nante zettai ni ienai…"],
        [102_860, "だけど メルト 目も合わせられない", "Dakedo meruto, me mo awaserarenai"],
        [108_390, "恋に恋なんてしないわ わたし", "Koi ni koi nante shinai wa watashi"],
        [114_880, "だって 君のことが… 好きなの", "Datte kimi no koto ga… suki na no"],
      ]),
    },
    {
      id: "world-is-mine",
      title: "World is Mine (CPK! Remix)",
      artist: "ryo (supercell), Hatsune Miku",
      album: { title: "CPK! Remix", year: "2026" },
      cover: "/covers/cpk-remix.avif",
      colour: "#39A2AD",
      durationMs: 226_000,
      ...ja,
      credit: fromFilm,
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
      // LRCLIB 29325975 (341 s, the EP's length): the song's opening, 13 lines.
      id: "kimi-no-shiranai-monogatari",
      title: "君の知らない物語",
      artist: "supercell",
      album: { title: "君の知らない物語 - EP", year: "2009", single: true },
      cover: "/covers/kimi-no-shiranai-monogatari.avif",
      colour: "#3D556A",
      durationMs: 341_053,
      ...ja,
      credit: owners,
      lyrics: lines([
        [470, "いつもどおりのある日の事", "Itsumo dōri no aru hi no koto"],
        [3_260, "君は突然立ち上がり言った", "Kimi wa totsuzen tachiagari itta"],
        [6_260, "「今夜星を見に行こう」", "“Kon'ya hoshi o mi ni ikō”"],
        [29_610, "「たまには良いこと言うんだね」", "“Tama ni wa ii koto iu n da ne”"],
        [32_340, "なんてみんなして言って笑った", "Nante minna shite itte waratta"],
        [35_220, "明かりもない道を", "Akari mo nai michi o"],
        [41_270, "バカみたいにはしゃいで歩いた", "Baka mitai ni hashaide aruita"],
        [44_110, "抱え込んだ孤独や不安に", "Kakaekonda kodoku ya fuan ni"],
        [46_850, "押しつぶされないように", "Oshitsubusarenai yō ni"],
        [54_980, "真っ暗な世界から見上げた", "Makkura na sekai kara miageta"],
        [61_130, "夜空は星が降るようで", "Yozora wa hoshi ga furu yō de"],
        [68_190, "いつからだろう君の事を", "Itsu kara darō kimi no koto o"],
        [75_050, "追いかける私がいた", "Oikakeru watashi ga ita"],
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
      ...ja,
      credit: fromFilm,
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
  ],
  startMs: 81_000,
  source: "Kaguya on repeat",
  playlists: [
    ["Kaguya on repeat", "ray"],
    ["ryo, then and now", "melt-10th-anniversary-mix"],
    ["Sing-along night", "world-is-mine"],
    ["Both rays", "ray-bump-of-chicken"],
  ],
  playing: `six songs from the film ${film} and around it, without sound`,
  credits: {
    title: "Songs in the featherplay demo: credits",
    heading: "Songs in the demo",
    description: `The six songs the featherplay website shows, from the film ${film} and around it: who made them and where their covers and lyrics come from.`,
    lede: ["The players on the home page show six songs, without sound: three from the film ", { text: film, work: true }, " and three around it. Songs and covers belong to their owners; featherplay isn’t connected with them."],
    sectionTitle: "Where they come from",
    lines: [
      [
        "Three are from ",
        { text: film, work: true },
        " (2026), by ryo (supercell) and BUMP OF CHICKEN, sung by Hatsune Miku and the film’s cast. The other three are the songs around it: BUMP OF CHICKEN’s own “ray” (2014), the original of the film’s, ryo (supercell) and やなぎなぎ’s “メルト 10th ANNIVERSARY MIX” (2017) and supercell’s “君の知らない物語” (2009). Songs and covers belong to their owners; featherplay isn’t connected with them.",
      ],
      ["The covers are the releases’ own artwork; titles, artists and lengths as Apple’s public iTunes Search API lists them."],
      ["The lyrics are short excerpts from LRCLIB’s public database (", { text: "lrclib.net", href: "https://lrclib.net/" }, "). The romanization under each line was typed for this site."],
    ],
    note: "The demo plays no sound: its clock, bar and lyrics move as the app’s would.",
  },
};
