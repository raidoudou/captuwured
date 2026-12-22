// For the tests: a 2D context that records what is drawn. A text is as wide
// as half its font size a character.

export class FakeContext {
  font = '10px sans-serif'
  fillStyle: unknown = '#000000'
  strokeStyle: unknown = '#000000'
  lineWidth = 1
  lineCap = 'butt'
  globalAlpha = 1
  textAlign = 'start'
  textBaseline = 'alphabetic'
  drawn: { op: string; args: unknown[]; fill: unknown; alpha: number }[] = []

  measureText(text: string): { width: number } {
    const px = Number(/([\d.]+)px/.exec(this.font)![1])
    return { width: text.length * px * 0.5 }
  }
  private record(op: string, args: unknown[]): void {
    this.drawn.push({ op, args, fill: this.fillStyle, alpha: this.globalAlpha })
  }
  private saved: object[] = []
  save = () => {
    const { font, fillStyle, strokeStyle, lineWidth, lineCap, globalAlpha, textAlign, textBaseline } = this
    this.saved.push({ font, fillStyle, strokeStyle, lineWidth, lineCap, globalAlpha, textAlign, textBaseline })
  }
  restore = () => void Object.assign(this, this.saved.pop())
  fillText = (...args: unknown[]) => this.record('fillText', args)
  drawImage = (...args: unknown[]) => this.record('drawImage', args)
  fillRect = (...args: unknown[]) => this.record('fillRect', args)
  roundRect = (...args: unknown[]) => this.record('roundRect', args)
  arc = (...args: unknown[]) => this.record('arc', args)
  moveTo = (...args: unknown[]) => this.record('moveTo', args)
  lineTo = (...args: unknown[]) => this.record('lineTo', args)
  setTransform = (...args: unknown[]) => this.record('setTransform', args)
  translate = (...args: unknown[]) => this.record('translate', args)
  rotate = (...args: unknown[]) => this.record('rotate', args)
  scale = (...args: unknown[]) => this.record('scale', args)
  fill = () => this.record('fill', [])
  stroke = () => this.record('stroke', [])
  clip = () => this.record('clip', [])
  beginPath = () => {}
  closePath = () => {}
  createLinearGradient = () => ({ addColorStop: () => {} })

  /// What was written.
  get texts(): string[] {
    return this.drawn.filter((d) => d.op === 'fillText').map((d) => String(d.args[0]))
  }
}