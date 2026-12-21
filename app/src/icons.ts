import {
  BookOpen01Icon, Brain02Icon, BubbleChatIcon, Bug01Icon, Calculator01Icon, Calendar03Icon, Camera01Icon, ChartLineData01Icon, Clock01Icon, CloudIcon, Compass01Icon,
  ComputerTerminal02Icon, DatabaseIcon, DiceIcon, FavouriteIcon, File01Icon, FlowerIcon, GameController03Icon, Globe02Icon, Home01Icon, Idea01Icon, Key01Icon, Leaf01Icon, Mail01Icon,
  MapsLocation01Icon, Mortarboard01Icon, MusicNote01Icon, PackageIcon, PaintBrush01Icon, PencilEdit01Icon, PuzzleIcon, Robot01Icon, Rocket01Icon, Search02Icon,
  ServerStack01Icon, Settings01Icon, SmartPhone01Icon, SourceCodeIcon, SquareLock02Icon, TestTube01Icon, Wrench01Icon,
} from "@hugeicons/core-free-icons";
import type { IconSvgElement } from "@hugeicons/react";

/** What a session can go by. The names are `ICONS` in crates/clawd/src/prefs.rs: the session picks one with `marigold icon`. */
export const ICONS: Record<string, IconSvgElement> = {
  book: BookOpen01Icon, brain: Brain02Icon, brush: PaintBrush01Icon, bug: Bug01Icon, calculator: Calculator01Icon, calendar: Calendar03Icon, camera: Camera01Icon,
  chart: ChartLineData01Icon, chat: BubbleChatIcon, clock: Clock01Icon, cloud: CloudIcon, code: SourceCodeIcon, compass: Compass01Icon, database: DatabaseIcon,
  dice: DiceIcon, file: File01Icon, flask: TestTube01Icon, flower: FlowerIcon, gamepad: GameController03Icon, gear: Settings01Icon, globe: Globe02Icon, hammer: Wrench01Icon,
  heart: FavouriteIcon, home: Home01Icon, key: Key01Icon, leaf: Leaf01Icon, lightbulb: Idea01Icon, lock: SquareLock02Icon, mail: Mail01Icon, map: MapsLocation01Icon,
  music: MusicNote01Icon, package: PackageIcon, pen: PencilEdit01Icon, phone: SmartPhone01Icon, puzzle: PuzzleIcon, robot: Robot01Icon, rocket: Rocket01Icon,
  search: Search02Icon, server: ServerStack01Icon, student: Mortarboard01Icon, terminal: ComputerTerminal02Icon,
};
