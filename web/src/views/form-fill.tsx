import { useMutation, useQuery } from '@tanstack/react-query'
import { CircleCheck } from 'lucide-react'
import { useState } from 'react'
import { useParams } from 'react-router'
import { toast } from 'sonner'
import { type Answer, type Choice, type FormSchema, FormRenderer, initialAnswer } from '@/components/form-renderer'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { useT } from '@/i18n'
import { api } from '@/lib/api'
import { errorMessage } from '@/lib/queries'

interface OpenForm { key: string; name: string; description: string | null; schema: FormSchema; dicts: Record<string, Choice[]> }

function Filler({ form }: { form: OpenForm }) {
  const t = useT()
  const s = t.forms
  const [answer, setAnswer] = useState<Answer>(() => initialAnswer(form.schema))
  const [done, setDone] = useState(false)
  const submit = useMutation({
    mutationFn: () => api.post(`/forms/fill/${form.key}`, answer),
    onSuccess: () => setDone(true),
    onError: (e) => toast.error(errorMessage(e)),
  })
  if (done) {
    return (
      <Card className="mx-auto w-full max-w-2xl">
        <CardContent className="grid justify-items-center gap-3 py-12 text-center">
          <CircleCheck className="size-10 text-emerald-600" />
          <p className="text-lg font-medium">{s.thanks}</p>
          <Button variant="outline" onClick={() => { setAnswer(initialAnswer(form.schema)); setDone(false) }}>{s.again}</Button>
        </CardContent>
      </Card>
    )
  }
  return (
    <Card className="mx-auto w-full max-w-2xl">
      <form className="contents" onSubmit={(e) => { e.preventDefault(); submit.mutate() }}>
        <CardHeader>
          <CardTitle className="text-xl">{form.name}</CardTitle>
          {form.description && <CardDescription>{form.description}</CardDescription>}
        </CardHeader>
        <CardContent>
          <FormRenderer schema={form.schema} value={answer} onChange={setAnswer} dicts={form.dicts} />
        </CardContent>
        <CardFooter className="justify-end">
          <Button type="submit" disabled={submit.isPending}>{s.submit}</Button>
        </CardFooter>
      </form>
    </Card>
  )
}

/** `/f/:key`: fill in a form built in the form designer. */
export function FormFillPage() {
  const { key = '' } = useParams()
  const { data, isLoading, error } = useQuery({ queryKey: ['form-fill', key], queryFn: () => api.get<OpenForm>(`/forms/fill/${key}`), retry: false })
  if (isLoading) return <Skeleton className="mx-auto h-96 w-full max-w-2xl" />
  if (error || !data) return <p className="py-16 text-center text-muted-foreground">{errorMessage(error)}</p>
  return <Filler key={data.key} form={data} />
}
