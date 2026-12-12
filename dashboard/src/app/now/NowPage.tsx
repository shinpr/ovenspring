import { Contact } from '../../components/Contact/Contact.tsx'
import { useShell } from '../Shell.tsx'
import { NowView } from './NowView.tsx'

export function NowPage() {
  const { overview } = useShell()
  if (overview.data === undefined) {
    return <Contact what="The factory's state" answeredAt={undefined} failed={overview.failed} />
  }
  return (
    <NowView
      overview={overview.data}
      now={new Date()}
      lostAt={overview.failed ? overview.answeredAt : undefined}
    />
  )
}
